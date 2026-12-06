import { describe, expect, it } from "vitest";
import type { ConversationSessionRow } from "../types";
import {
  classifyProjectPath,
  groupCatalogRowsByProject,
  isProjectGroupExpanded,
  normalizeProjectGroupKey,
} from "./conversationCatalogGrouping";

function makeRow(
  sessionId: string,
  overrides: Partial<ConversationSessionRow> = {},
): ConversationSessionRow {
  return {
    source: "claude",
    session_id: sessionId,
    title: `Title ${sessionId}`,
    project: "/Users/alice/repos/alpha",
    canonical_project: "",
    model: "claude-sonnet-4-5",
    started_at: "2026-12-01T10:00:00Z",
    ended_at: "2026-12-01T10:05:00Z",
    source_file: `${sessionId}.jsonl`,
    source_files: [`${sessionId}.jsonl`],
    capabilities: ["messages"],
    support_status: "complete",
    file_available: true,
    total_tokens: 1000,
    cost: 0.01,
    unpriced: false,
    ...overrides,
  };
}

describe("classifyProjectPath", () => {
  it("classifies normal repository paths across POSIX, Windows, and WSL as projects", () => {
    expect(classifyProjectPath("/Users/alice/repos/mabiao")).toBe("project");
    expect(classifyProjectPath("/home/alice/work/service-a")).toBe("project");
    expect(classifyProjectPath("C:\\Users\\alice\\repos\\mabiao")).toBe("project");
    expect(classifyProjectPath("D:/projects/web-app")).toBe("project");
    expect(classifyProjectPath("\\\\wsl.localhost\\Ubuntu\\home\\alice\\code\\app")).toBe("project");
    // A dot segment nested inside a normal project is not $HOME/.*
    expect(classifyProjectPath("/Users/alice/repos/app/.worktrees/feature")).toBe("project");
  });

  it("folds system roots, temp directories, hidden $HOME/.* directories, and empty paths into other", () => {
    // Empty / relative dot
    expect(classifyProjectPath("")).toBe("other");
    expect(classifyProjectPath("   ")).toBe("other");
    expect(classifyProjectPath(".")).toBe("other");

    // System roots
    expect(classifyProjectPath("/")).toBe("other");
    expect(classifyProjectPath("/Users")).toBe("other");
    expect(classifyProjectPath("/home")).toBe("other");
    expect(classifyProjectPath("/root")).toBe("other");
    expect(classifyProjectPath("/var")).toBe("other");
    expect(classifyProjectPath("/etc")).toBe("other");
    expect(classifyProjectPath("C:\\")).toBe("other");
    expect(classifyProjectPath("C:/")).toBe("other");
    expect(classifyProjectPath("D:\\")).toBe("other");
    expect(classifyProjectPath("C:\\Windows")).toBe("other");
    expect(classifyProjectPath("C:\\Users")).toBe("other");

    // Temporary directories across macOS, Linux, Windows, WSL
    expect(classifyProjectPath("/tmp")).toBe("other");
    expect(classifyProjectPath("/tmp/codex-run-42")).toBe("other");
    expect(classifyProjectPath("/private/tmp/check")).toBe("other");
    expect(classifyProjectPath("/var/tmp/build")).toBe("other");
    expect(classifyProjectPath("/private/var/tmp/build")).toBe("other");
    expect(classifyProjectPath("/var/folders/ab/cd1234/T/work")).toBe("other");
    expect(classifyProjectPath("/private/var/folders/ab/cd1234/T/work")).toBe("other");
    expect(classifyProjectPath("C:\\Users\\alice\\AppData\\Local\\Temp")).toBe("other");
    expect(classifyProjectPath("C:\\Users\\alice\\AppData\\Local\\Temp\\run-1")).toBe("other");
    expect(classifyProjectPath("c:/users/alice/appdata/local/temp/nested/dir")).toBe("other");
    expect(classifyProjectPath("C:\\Windows\\Temp\\probe")).toBe("other");
    expect(classifyProjectPath("C:\\Temp\\probe")).toBe("other");
    expect(classifyProjectPath("\\\\wsl.localhost\\Ubuntu\\tmp\\session")).toBe("other");

    // $HOME/.* hidden directories across macOS, Linux, Windows, WSL, and tilde
    expect(classifyProjectPath("/Users/alice/.claude")).toBe("other");
    expect(classifyProjectPath("/Users/alice/.config/opencode")).toBe("other");
    expect(classifyProjectPath("/Users/alice/.local/share/opencode")).toBe("other");
    expect(classifyProjectPath("/home/alice/.codex/sessions")).toBe("other");
    expect(classifyProjectPath("/root/.cache/tool")).toBe("other");
    expect(classifyProjectPath("C:\\Users\\alice\\.claude")).toBe("other");
    expect(classifyProjectPath("C:\\Users\\alice\\.codex\\work")).toBe("other");
    expect(classifyProjectPath("~/.gemini/tmp")).toBe("other");
    expect(classifyProjectPath("\\\\wsl.localhost\\Ubuntu\\home\\alice\\.config\\app")).toBe("other");
  });

  it("classifies temporary draft and scratch workspaces into draft even under temp or $HOME/.*", () => {
    expect(classifyProjectPath("/Users/alice/scratch")).toBe("draft");
    expect(classifyProjectPath("/Users/alice/scratch/quick-test")).toBe("draft");
    expect(classifyProjectPath("/Users/alice/drafts/idea-1")).toBe("draft");
    expect(classifyProjectPath("/Users/alice/.codex/scratch")).toBe("draft");
    expect(classifyProjectPath("/tmp/scratch-123")).toBe("draft");
    expect(classifyProjectPath("/var/folders/xx/yy/T/draft-workspace")).toBe("draft");
    expect(classifyProjectPath("C:\\Users\\alice\\AppData\\Local\\Temp\\draft_1")).toBe("draft");
    expect(classifyProjectPath("C:\\Users\\alice\\scratchpad\\note")).toBe("draft");
    expect(classifyProjectPath("/Users/alice/.gemini/antigravity/playground/demo")).toBe("draft");
  });
});

describe("normalizeProjectGroupKey", () => {
  it("normalizes trailing slashes and Windows drive letter casing without breaking POSIX case", () => {
    expect(normalizeProjectGroupKey("/Users/alice/repos/app/")).toBe("/Users/alice/repos/app");
    expect(normalizeProjectGroupKey("C:\\Users\\Alice\\Repo\\")).toBe("c:/users/alice/repo");
    expect(normalizeProjectGroupKey("c:/users/alice/repo")).toBe("c:/users/alice/repo");
    expect(normalizeProjectGroupKey("/")).toBe("/");
  });
});

describe("groupCatalogRowsByProject", () => {
  it("groups by canonical_project, sorts project groups by latest session desc, and puts draft and other at the bottom", () => {
    const rows = [
      makeRow("tmp-1", {
        project: "/tmp/experiment",
        ended_at: "2026-12-06T12:00:00Z",
      }),
      makeRow("old-proj", {
        project: "/Users/alice/repos/beta",
        ended_at: "2026-12-05T08:00:00Z",
      }),
      makeRow("wt-new", {
        project: "/Users/alice/repos/alpha/.claude/worktrees/feat-1",
        canonical_project: "/Users/alice/repos/alpha",
        ended_at: "2026-12-06T11:00:00Z",
      }),
      makeRow("alpha-old", {
        project: "/Users/alice/repos/alpha",
        canonical_project: "/Users/alice/repos/alpha",
        ended_at: "2026-12-04T08:00:00Z",
      }),
      makeRow("draft-1", {
        project: "/Users/alice/scratch/try-it",
        ended_at: "2026-12-06T13:00:00Z",
      }),
      makeRow("dot-1", {
        project: "/Users/alice/.claude",
        ended_at: "2026-12-06T12:30:00Z",
      }),
      makeRow("root-1", {
        project: "/",
        ended_at: "2026-12-06T10:00:00Z",
      }),
    ];

    const groups = groupCatalogRowsByProject(rows);
    expect(groups.map((group) => ({ kind: group.kind, key: group.key, ids: group.rows.map((r) => r.session_id) }))).toEqual([
      { kind: "project", key: "/Users/alice/repos/alpha", ids: ["wt-new", "alpha-old"] },
      { kind: "project", key: "/Users/alice/repos/beta", ids: ["old-proj"] },
      { kind: "draft", key: "__draft__", ids: ["draft-1"] },
      { kind: "other", key: "__other__", ids: ["tmp-1", "dot-1", "root-1"] },
    ]);
    expect(groups[0]?.label).toBe("alpha");
    expect(groups[0]?.defaultExpanded).toBe(true);
    expect(groups[2]?.defaultExpanded).toBe(true);
    expect(groups[3]?.defaultExpanded).toBe(false);
  });

  it("compares timestamps accurately across different timezone offsets", () => {
    const rows = [
      makeRow("utc-older", {
        project: "/Users/alice/repos/older",
        ended_at: "2026-12-06T09:00:00Z",
      }),
      makeRow("local-newer", {
        project: "/Users/alice/repos/newer",
        // 17:30+08:00 == 09:30Z, newer than 09:00Z despite lexicographical comparison quirks
        ended_at: "2026-12-06T17:30:00+08:00",
      }),
    ];
    const groups = groupCatalogRowsByProject(rows);
    expect(groups.map((group) => group.label)).toEqual(["newer", "older"]);
  });

  it("auto-expands all matching groups while searching, including other folders and manually collapsed projects", () => {
    const otherGroup = { key: "__other__", defaultExpanded: false };
    const projectGroup = { key: "/Users/alice/repos/alpha", defaultExpanded: true };
    const manualOverrides = { [projectGroup.key]: false };

    // Not searching: respects defaultExpanded and manualOverrides
    expect(isProjectGroupExpanded(otherGroup, false, manualOverrides, {})).toBe(false);
    expect(isProjectGroupExpanded(projectGroup, false, manualOverrides, {})).toBe(false);

    // Searching: auto-expands both unless explicitly toggled during this search
    expect(isProjectGroupExpanded(otherGroup, true, manualOverrides, {})).toBe(true);
    expect(isProjectGroupExpanded(projectGroup, true, manualOverrides, {})).toBe(true);
    expect(isProjectGroupExpanded(otherGroup, true, manualOverrides, { [otherGroup.key]: false })).toBe(false);
  });
});
