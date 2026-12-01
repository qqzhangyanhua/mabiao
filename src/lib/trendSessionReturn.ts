import type { TrendMetric } from "./trendMetric";

/** 从时段会话打开对话记录前记下的使用统计位置。只活在内存里，刷新即丢。 */
export type TrendSessionReturn = {
  metric: TrendMetric;
  bucket: string;
  search: string;
  page: number;
  scrollTop: number;
};

let pending: TrendSessionReturn | null = null;

export function rememberTrendSessionReturn(state: TrendSessionReturn): void {
  pending = state;
}

export function peekTrendSessionReturn(): TrendSessionReturn | null {
  return pending;
}

export function clearTrendSessionReturn(): void {
  pending = null;
}
