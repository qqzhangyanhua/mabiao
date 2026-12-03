import type { Breakdown } from "../api/types";

/** 未匹配到项目时 id 为空。真实项目名原样保留。 */
export function projectBreakdownLabel(row: Breakdown, unassigned: string): string {
  return row.id === null ? unassigned : row.label;
}
