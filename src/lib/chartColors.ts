import {
  BRAND_BY_SLUG,
  BRAND_CHART_COLORS,
  DEFAULT_BRAND_CHART_COLOR,
  type BrandId,
} from "../generated/displayIdentity";

export type OpenColorDimension = "model" | "project" | "provider" | "tool_category";

/** 折叠后的 Other / 未标注 / 无品牌条目统一使用中性灰，不与开放维度色板冲突。 */
export const OTHER_CHART_COLOR = DEFAULT_BRAND_CHART_COLOR;

/**
 * 开放维度（模型、项目、Provider、工具分类）哈希锁色使用的均衡色板（深/浅主题均具高可读性）。
 * 不包含 `#64748b`（保留给 Other 与未知/无品牌默认色）。
 */
export const OPEN_DIMENSION_PALETTE = [
  "#8b6cff",
  "#22d3ee",
  "#34d399",
  "#f59e0b",
  "#f472b6",
  "#3b82f6",
  "#ea580c",
  "#a78bfa",
  "#2dd4bf",
  "#fb7185",
  "#38bdf8",
  "#84cc16",
  "#e879f9",
  "#fbbf24",
  "#059669",
  "#0284c7",
] as const;

const UNLABELED_KEYS = new Set(["", "（未标注）", "(unlabeled)", "其他", "other"]);

function fnv1a32(input: string): number {
  let hash = 0x811c9dc5;
  const bytes = new TextEncoder().encode(input);
  for (let i = 0; i < bytes.length; i += 1) {
    hash ^= bytes[i];
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return hash >>> 0;
}

/** 来源与品牌图表色严格复用 ADR 0028 生成表，不另建映射表。 */
export function brandChartColor(brand: BrandId): string {
  return BRAND_CHART_COLORS[brand];
}

/** 按来源或官方额度提供方 slug 查 ADR 0028 生成的确定性品牌图表色。 */
export function sourceChartColor(slug: string): string {
  if (Object.hasOwn(BRAND_BY_SLUG, slug)) {
    const brand = BRAND_BY_SLUG[slug as keyof typeof BRAND_BY_SLUG];
    if (brand) {
      return BRAND_CHART_COLORS[brand];
    }
  }
  return DEFAULT_BRAND_CHART_COLOR;
}

/**
 * 为开放维度条目返回确定性 FNV-1a 哈希锁色。
 * 只要维度与条目名不变，筛选变化或排名波动时图例、柱条与曲线颜色均保持稳定。
 */
export function openDimensionColor(dimension: OpenColorDimension, key: string): string {
  const normalized = key.trim().toLowerCase();
  if (UNLABELED_KEYS.has(normalized)) {
    return OTHER_CHART_COLOR;
  }
  const index = fnv1a32(`${dimension}\0${normalized}`) % OPEN_DIMENSION_PALETTE.length;
  return OPEN_DIMENSION_PALETTE[index];
}
