import { describe, expect, it } from "vitest";
import { conversationSession } from "./conversationHookTestSupport";
import { groupCatalogRowsByProject } from "./conversationCatalogGrouping";
import {
  claudeRelocateCandidatesFromRows,
  extractClaudeStorageDir,
  groupHasRelocatableClaudeProject,
  validateRelocateTargetPath,
} from "./claudeRelocate";

describe("claudeRelocate pure helpers", () => {
  it("extracts storage directory from top-level claude jsonl path and ignores subagents or non-jsonl", () => {
    expect(
      extractClaudeStorageDir("/Users/alice/.claude/projects/-workspace-old/sess-1.jsonl"),
    ).toBe("/Users/alice/.claude/projects/-workspace-old");
    expect(
      extractClaudeStorageDir("C:\\Users\\alice\\.claude\\projects\\-work-old\\sess-1.jsonl"),
    ).toBe("C:\\Users\\alice\\.claude\\projects\\-work-old");
    expect(
      extractClaudeStorageDir(
        "/Users/alice/.claude/projects/-workspace-old/sess-1/subagents/agent-1.jsonl",
      ),
    ).toBeNull();
    expect(extractClaudeStorageDir("/Users/alice/.claude/projects/-workspace-old/db.sqlite")).toBeNull();
  });

  it("collects deduplicated pure-file Claude project candidates and skips non-Claude sources", () => {
    const claudeA1 = conversationSession("c-a1", {
      source: "claude",
      project: "/workspace/alpha/",
      source_file: "/Users/alice/.claude/projects/-workspace-alpha/c-a1.jsonl",
    });
    const claudeA2 = conversationSession("c-a2", {
      source: "claude",
      project: "/workspace/alpha",
      source_file: "/Users/alice/.claude/projects/-workspace-alpha/c-a2.jsonl",
    });
    const claudeWt = conversationSession("c-wt", {
      source: "claude",
      project: "/workspace/alpha/.claude/worktrees/feat-1",
      canonical_project: "/workspace/alpha",
      source_file: "/Users/alice/.claude/projects/-workspace-alpha--claude-worktrees-feat-1/c-wt.jsonl",
    });
    const codexRow = conversationSession("x-1", {
      source: "codex",
      project: "/workspace/beta",
    });
    const unavailableClaude = conversationSession("c-gone", {
      source: "claude",
      project: "/workspace/gone",
      file_available: false,
    });

    const candidates = claudeRelocateCandidatesFromRows([
      claudeA1,
      claudeA2,
      claudeWt,
      codexRow,
      unavailableClaude,
    ]);
    expect(candidates).toEqual([
      {
        projectPath: "/workspace/alpha",
        storageDir: "/Users/alice/.claude/projects/-workspace-alpha",
        sessionCount: 2,
      },
      {
        projectPath: "/workspace/alpha/.claude/worktrees/feat-1",
        storageDir: "/Users/alice/.claude/projects/-workspace-alpha--claude-worktrees-feat-1",
        sessionCount: 1,
      },
    ]);

    const groups = groupCatalogRowsByProject([claudeA1, codexRow]);
    const alphaGroup = groups.find((g) => g.label === "alpha")!;
    const betaGroup = groups.find((g) => g.label === "beta")!;
    expect(groupHasRelocatableClaudeProject(alphaGroup)).toBe(true);
    expect(groupHasRelocatableClaudeProject(betaGroup)).toBe(false);
  });

  it("validates target absolute path before invoking preview", () => {
    expect(validateRelocateTargetPath("/workspace/old", "")).toBeTruthy();
    expect(validateRelocateTargetPath("/workspace/old", "relative/new")).toBeTruthy();
    expect(validateRelocateTargetPath("/workspace/old", "/workspace/../escape")).toBeTruthy();
    expect(validateRelocateTargetPath("/workspace/old", "/workspace/old/")).toBeTruthy();
    expect(validateRelocateTargetPath("/workspace/old", "/workspace/new")).toBeNull();
    expect(validateRelocateTargetPath("C:\\work\\old", "C:\\work\\new")).toBeNull();
  });
});
