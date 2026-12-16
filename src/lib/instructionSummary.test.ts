import { describe, expect, it } from "vitest";
import type {
  GlobalInstructionDto,
  GlobalInstructionFile,
  GlobalInstructionSourceRow,
  InstructionCheckupFinding,
} from "../types";
import {
  countLines,
  fileBudget,
  filterInstructionSources,
  findCheckupTarget,
  highlightSnippetParts,
  summarizeInstructions,
  utf8ByteLength,
} from "./instructionSummary";

function file(overrides: Partial<GlobalInstructionFile> = {}): GlobalInstructionFile {
  return {
    kind: "file",
    display_path: "~/.claude/CLAUDE.md",
    abs_path: "/tmp/.claude/CLAUDE.md",
    byte_size: 16,
    modified_at: "2026-12-01T00:00:00Z",
    load_status: "loaded",
    evidence: "verified",
    content: "hello\nworld\n",
    error: null,
    note: null,
    action: null,
    editable: true,
    ...overrides,
  };
}

describe("instructionSummary", () => {
  it("counts lines and UTF-8 bytes accurately", () => {
    expect(countLines("")).toBe(0);
    expect(countLines("a\n")).toBe(1);
    expect(countLines("a\nb\n")).toBe(2);
    expect(countLines("a\nb")).toBe(2);
    expect(utf8ByteLength("中文")).toBe(6);
  });

  it("computes budgets for Claude lines and Codex/Dsh aggregate bytes", () => {
    const claudeOk = fileBudget("claude", "a\n".repeat(10), 0, true);
    expect(claudeOk).toEqual({
      unit: "lines",
      used: 10,
      limit: 200,
      status: "ok",
      scope: "file",
    });
    expect(fileBudget("claude", "a\n".repeat(170), 0, true)?.status).toBe("near");
    expect(fileBudget("claude", "a\n".repeat(201), 0, true)?.status).toBe("over");

    const codexNear = fileBudget("codex", "a".repeat(10_000), 17_000, true);
    expect(codexNear).toMatchObject({
      unit: "bytes",
      used: 27_000,
      limit: 32 * 1024,
      status: "near",
      scope: "source",
    });
    expect(fileBudget("dsh", "a".repeat(70_000), 0, true)?.status).toBe("over");
    expect(fileBudget("gemini", "hello", 0, true)).toBeNull();
  });

  it("summarizes loaded sources, findings, and dirty drafts", () => {
    const dto: GlobalInstructionDto = {
      sources: [
        { source: "claude", application: "Claude", files: [file({ byte_size: 100 })] },
        {
          source: "gemini",
          application: "Gemini",
          files: [
            file({
              display_path: "~/.gemini/GEMINI.md",
              load_status: "not_created",
              byte_size: 0,
              content: "",
            }),
          ],
        },
      ],
      findings: [
        {
          kind: "over_limit",
          severity: "critical",
          source: "claude",
          application: "Claude",
          display_path: "~/.claude/CLAUDE.md",
          problem: "over",
          consequence: "cut",
        },
      ],
      selected_project: null,
      projects: [],
      hints: [],
      cross_tool: [],
      investments: [],
      imbalances: [],
      claude_memories: [],
    };
    expect(summarizeInstructions(dto, { "claude:~/.claude/CLAUDE.md": "edited" })).toEqual({
      totalSources: 2,
      loadedSources: 1,
      loadedFiles: 1,
      totalLoadedBytes: 100,
      findingsTotal: 1,
      urgentFindings: 1,
      memoryRepos: 0,
      dirtyCount: 1,
    });
  });

  it("filters sources by search query and filter mode", () => {
    const sources: GlobalInstructionSourceRow[] = [
      { source: "claude", application: "Claude", files: [file({ content: "use pnpm" })] },
      {
        source: "codex",
        application: "Codex",
        files: [
          file({
            display_path: "~/.codex/rules/foo.md",
            load_status: "present_unloaded",
            content: "ignored",
          }),
        ],
      },
      {
        source: "gemini",
        application: "Gemini",
        files: [
          file({
            display_path: "~/.gemini/GEMINI.md",
            load_status: "not_created",
            content: "",
          }),
        ],
      },
    ];

    expect(filterInstructionSources(sources, "pnpm", "all", []).active.map((r) => r.source)).toEqual([
      "claude",
    ]);
    expect(filterInstructionSources(sources, "", "loaded", []).active.map((r) => r.source)).toEqual([
      "claude",
    ]);
    expect(
      filterInstructionSources(sources, "", "attention", []).active.map((r) => r.source),
    ).toEqual(["codex"]);
    expect(filterInstructionSources(sources, "", "idle", []).idle.map((r) => r.source)).toEqual([
      "gemini",
    ]);
  });

  it("resolves checkup targets and highlights snippet keywords case-insensitively", () => {
    const sources: GlobalInstructionSourceRow[] = [
      { source: "claude", application: "Claude", files: [file()] },
      {
        source: "codex",
        application: "Codex",
        files: [file({ display_path: "~/.codex/AGENTS.md" })],
      },
    ];
    const fileFinding: InstructionCheckupFinding = {
      kind: "empty",
      severity: "high",
      source: "claude",
      application: "Claude",
      display_path: "~/.claude/CLAUDE.md",
      problem: "",
      consequence: "",
    };
    expect(findCheckupTarget(fileFinding, sources)).toEqual({
      kind: "file",
      source: "claude",
      id: "claude:~/.claude/CLAUDE.md",
      isIdle: false,
    });
    expect(
      findCheckupTarget({ ...fileFinding, source: "codex", display_path: "" }, sources),
    ).toEqual({
      kind: "source",
      source: "codex",
      isIdle: false,
    });
    expect(
      findCheckupTarget(
        { ...fileFinding, kind: "auto_memory", display_path: "自动记忆" },
        sources,
      ),
    ).toEqual({ kind: "memory", displayPath: "自动记忆" });
    expect(
      findCheckupTarget({ ...fileFinding, kind: "orphan_memories" }, sources),
    ).toBeNull();

    expect(highlightSnippetParts("Always use Tailwind CSS here", "tailwind")).toEqual([
      { text: "Always use ", hit: false },
      { text: "Tailwind", hit: true },
      { text: " CSS here", hit: false },
    ]);
  });
});
