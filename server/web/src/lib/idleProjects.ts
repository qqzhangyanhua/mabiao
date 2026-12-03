import type { AdminProject, Breakdown } from "../api/types";

/** 当前区间没有用量、但仍然有效的项目，补成 0，方便管理员改名或合并。 */
export function withIdleProjects(rows: Breakdown[], live: AdminProject[]): Breakdown[] {
  const seen = new Set(rows.map((row) => row.id).filter((id): id is number => id !== null));
  const idle = live
    .filter((project) => !seen.has(project.id))
    .map((project) => ({
      key: project.key,
      label: project.name,
      id: project.id,
      record_count: 0,
      total_tokens: 0,
      cost_snapshot: 0,
      unified_cost: 0,
      unpriced_count: 0,
      session_count: 0,
    }));
  return idle.length === 0 ? rows : [...rows, ...idle];
}
