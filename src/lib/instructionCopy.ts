import type { InstructionCheckupFinding } from "../types";
import { t } from "../i18n/index";

function group(text: string, pattern: RegExp): string[] | null {
  const match = pattern.exec(text);
  return match ? match.slice(1) : null;
}

export function checkupProblem(finding: InstructionCheckupFinding): string {
  switch (finding.kind) {
    case "empty":
      return t("{v0} 存在但是 0 字节，等于没有写过内容。", { v0: finding.display_path });
    case "override_shields":
      return t("override 文件存在，因此 {v0} 被屏蔽。", { v0: finding.display_path });
    case "present_unloaded":
      return t("{v0} 在磁盘上，但原生 {v1} 不会加载。", {
        v0: finding.display_path,
        v1: finding.application,
      });
    case "over_limit":
      return overLimitProblem(finding);
    case "near_limit":
      return nearLimitProblem(finding);
    case "auto_memory":
      return autoMemoryProblem(finding.problem);
    case "orphan_memories":
      return orphanProblem(finding.problem);
  }
}

export function checkupConsequence(finding: InstructionCheckupFinding): string {
  switch (finding.kind) {
    case "empty":
      return t("{v0} 会把它当全局指令加载，但每次会话都读到空文本，偏好不会生效。", {
        v0: finding.application,
      });
    case "override_shields":
      return t("{v0} 只读 override。基础文件里的偏好当前不会生效；忘了关掉临时覆盖就会一直吃覆盖内容。", {
        v0: finding.application,
      });
    case "present_unloaded":
      return t("改这份文件不会改变 {v0} 的行为，容易误以为指令已经生效。", {
        v0: finding.application,
      });
    default:
      return t(finding.consequence);
  }
}

export function instructionImbalanceNote(note: string): string {
  const match = group(
    note,
    /^(.+) 占本机用量的 (\d+)%，已加载的全局指令只有 (\d+) 字节。用量高的来源，指令投入明显偏低。$/,
  );
  if (!match) {
    return note;
  }
  return t("{v0} 占本机用量的 {v1}%，已加载的全局指令只有 {v2} 字节。用量高的来源，指令投入明显偏低。", {
    v0: match[0] ?? "",
    v1: match[1] ?? "",
    v2: match[2] ?? "",
  });
}

function overLimitProblem(finding: InstructionCheckupFinding): string {
  const memory = group(finding.problem, /有 (\d+) 行、(\d+) 字节，超过自动记忆索引/);
  if (memory) {
    return t("{v0} 有 {v1} 行、{v2} 字节，超过自动记忆索引的加载上限（200 行或 25KB，先到为准）。", {
      v0: finding.display_path,
      v1: memory[0] ?? "",
      v2: memory[1] ?? "",
    });
  }
  const lines = group(finding.problem, /有 (\d+) 行，已超过 200 行/);
  if (lines) {
    return t("{v0} 有 {v1} 行，已超过 200 行。", { v0: finding.display_path, v1: lines[0] ?? "" });
  }
  const bytes = group(finding.problem, /合计 (\d+) 字节，已超过 (\d+) 字节上限/);
  if (bytes) {
    return t("{v0} 已加载的全局指令合计 {v1} 字节，已超过 {v2} 字节上限。", {
      v0: finding.application,
      v1: bytes[0] ?? "",
      v2: bytes[1] ?? "",
    });
  }
  return finding.problem;
}

function nearLimitProblem(finding: InstructionCheckupFinding): string {
  const memory = group(finding.problem, /有 (\d+) 行、(\d+) 字节，已接近自动记忆索引/);
  if (memory) {
    return t("{v0} 有 {v1} 行、{v2} 字节，已接近自动记忆索引的加载上限。", {
      v0: finding.display_path,
      v1: memory[0] ?? "",
      v2: memory[1] ?? "",
    });
  }
  const lines = group(finding.problem, /有 (\d+) 行，已接近 200 行/);
  if (lines) {
    return t("{v0} 有 {v1} 行，已接近 200 行。", { v0: finding.display_path, v1: lines[0] ?? "" });
  }
  const bytes = group(finding.problem, /合计 (\d+) 字节，已接近 (\d+) 字节上限/);
  if (bytes) {
    return t("{v0} 已加载的全局指令合计 {v1} 字节，已接近 {v2} 字节上限。", {
      v0: finding.application,
      v1: bytes[0] ?? "",
      v2: bytes[1] ?? "",
    });
  }
  return finding.problem;
}

function autoMemoryProblem(problem: string): string {
  const count = group(problem, /在 (\d+) 个仓库/);
  if (!count) {
    return problem;
  }
  return t("检测到 Claude 在 {v0} 个仓库写了自动记忆。", { v0: count[0] ?? "" });
}

function orphanProblem(problem: string): string {
  const range = group(problem, /残留 (\d+) 条 memories，时间范围 (\d{4}-\d{2}-\d{2}) 至 (\d{4}-\d{2}-\d{2})/);
  if (range) {
    return t("检测到 Cursor 残留 {v0} 条 memories，时间范围 {v1} 至 {v2}。", {
      v0: range[0] ?? "",
      v1: range[1] ?? "",
      v2: range[2] ?? "",
    });
  }
  const day = group(problem, /残留 (\d+) 条 memories，时间范围 (\d{4}-\d{2}-\d{2})/);
  if (day) {
    return t("检测到 Cursor 残留 {v0} 条 memories，时间范围 {v1}。", {
      v0: day[0] ?? "",
      v1: day[1] ?? "",
    });
  }
  const count = group(problem, /残留 (\d+) 条 memories/);
  if (count) {
    return t("检测到 Cursor 残留 {v0} 条 memories。", { v0: count[0] ?? "" });
  }
  return problem;
}
