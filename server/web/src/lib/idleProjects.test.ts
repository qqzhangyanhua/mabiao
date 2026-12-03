import { describe, expect, it } from "vitest";
import type { AdminProject, Breakdown } from "../api/types";
import { withIdleProjects } from "./idleProjects";

const used: Breakdown = {
  key: "git:github.com/team/alpha",
  label: "alpha",
  id: 11,
  record_count: 1,
  total_tokens: 22,
  cost_snapshot: 1,
  unified_cost: 1,
  unpriced_count: 0,
  session_count: 0,
};

function project(id: number, name: string): AdminProject {
  return {
    id,
    name,
    key: `git:${name}`,
    git_remote: `github.com/${name}`,
    created_at: "2026-03-01T00:00:00Z",
    session_count: 0,
    usage_record_count: 0,
    merged_count: 0,
  };
}

describe("withIdleProjects", () => {
  it("appends active projects that have no usage in the current rows", () => {
    const rows = withIdleProjects([used], [project(11, "alpha"), project(12, "idle-repo")]);
    expect(rows.map((row) => row.label)).toEqual(["alpha", "idle-repo"]);
    expect(rows[1]).toMatchObject({ id: 12, record_count: 0, total_tokens: 0, unified_cost: 0 });
  });
});