import { describe, expect, it } from "vitest";
import { setActiveLocale } from "../i18n/runtime";
import type { InstructionCheckupFinding } from "../types";
import { checkupConsequence, checkupProblem, instructionImbalanceNote } from "./instructionCopy";

function finding(
  patch: Partial<InstructionCheckupFinding> &
    Pick<InstructionCheckupFinding, "kind" | "problem" | "consequence">,
): InstructionCheckupFinding {
  return {
    severity: "high",
    source: "claude",
    application: "Claude",
    display_path: "~/.claude/CLAUDE.md",
    ...patch,
  };
}

describe("checkup copy", () => {
  it("translates an empty file, a byte overflow, leftover memories, and auto memory", () => {
    const empty = finding({
      kind: "empty",
      problem: "~/.claude/CLAUDE.md 存在但是 0 字节，等于没有写过内容。",
      consequence: "Claude 会把它当全局指令加载，但每次会话都读到空文本，偏好不会生效。",
    });
    const bytes = finding({
      kind: "over_limit",
      application: "Codex",
      display_path: "",
      problem: "Codex 已加载的全局指令合计 40000 字节，已超过 32768 字节上限。",
      consequence: "超出部分会被静默截断，排在后面的指令等于没写。",
    });
    const orphan = finding({
      kind: "orphan_memories",
      source: "cursor",
      application: "Cursor",
      display_path: "cursor/pendingMemories",
      problem: "检测到 Cursor 残留 3 条 memories，时间范围 2026-01-02 至 2026-03-04。",
      consequence: "Memories 功能已从 Cursor 移除，管理入口不存在，这批数据既看不到也删不掉。",
    });
    const memory = finding({
      kind: "auto_memory",
      display_path: "自动记忆",
      problem: "检测到 Claude 在 4 个仓库写了自动记忆。",
      consequence: "每次会话开始会把 MEMORY.md 开头注入上下文，这些笔记正在影响 Claude 的行为。",
    });
    expect(checkupProblem(empty)).toBe(empty.problem);
    expect(checkupConsequence(empty)).toBe(empty.consequence);
    expect(checkupProblem(bytes)).toBe(bytes.problem);
    expect(checkupProblem(orphan)).toBe(orphan.problem);
    expect(checkupProblem(memory)).toBe(memory.problem);
    setActiveLocale("en");
    try {
      expect(checkupProblem(empty)).toBe(
        "~/.claude/CLAUDE.md exists but is 0 bytes, so it has no content.",
      );
      expect(checkupConsequence(empty)).toBe(
        "Claude loads it as a global instruction, but every session reads empty text, so the preferences do not apply.",
      );
      expect(checkupProblem(bytes)).toBe(
        "Codex has 40000 bytes of loaded global instructions, over the 32768 byte limit.",
      );
      expect(checkupConsequence(bytes)).toBe(
        "The overflow is truncated silently. Instructions past the cut are as if unwritten.",
      );
      expect(checkupProblem(orphan)).toBe("Found 3 leftover Cursor memories, from 2026-01-02 to 2026-03-04.");
      expect(checkupProblem(memory)).toBe("Claude wrote auto memory in 4 repositories.");
      expect(checkupConsequence(memory)).toBe(
        "The start of MEMORY.md is injected at the beginning of every session, so these notes are affecting Claude.",
      );
    } finally {
      setActiveLocale("zh-CN");
    }
  });

  it("translates a high-usage instruction note", () => {
    const note = "Claude 占本机用量的 80%，已加载的全局指令只有 12 字节。用量高的来源，指令投入明显偏低。";
    expect(instructionImbalanceNote(note)).toBe(note);
    setActiveLocale("en");
    try {
      expect(instructionImbalanceNote(note)).toBe(
        "Claude is 80% of local usage, and the loaded global instructions are only 12 bytes. A high-usage source has very little instruction text.",
      );
    } finally {
      setActiveLocale("zh-CN");
    }
  });
});
