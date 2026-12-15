import type { ConversationProjectGroup } from "./conversationCatalogGrouping";
import type { ConversationSessionRow } from "../types";

export type ClaudeRelocateCandidate = {
  projectPath: string;
  storageDir: string | null;
  sessionCount: number;
};

function stripTrailingSeparators(raw: string): string {
  let end = raw.length;
  while (end > 1 && (raw[end - 1] === "/" || raw[end - 1] === "\\")) {
    if (end === 3 && raw[1] === ":") {
      break;
    }
    end -= 1;
  }
  return raw.slice(0, end);
}

function isAbsoluteProjectPath(raw: string): boolean {
  if (raw.startsWith("/")) {
    return true;
  }
  if (/^[a-zA-Z]:[\\/]/.test(raw)) {
    return true;
  }
  return raw.startsWith("\\\\") || raw.startsWith("//");
}

function hasParentDirSegment(raw: string): boolean {
  return raw.split(/[\\/]+/).some((segment) => segment === "..");
}

/** 从顶层 Claude Code `.jsonl` 会话文件路径提取所在项目存储目录；子代理与非 `.jsonl` 路径返回 `null`。 */
export function extractClaudeStorageDir(sourceFile: string | undefined | null): string | null {
  const trimmed = sourceFile?.trim() ?? "";
  if (!trimmed || !trimmed.toLowerCase().endsWith(".jsonl")) {
    return null;
  }
  const lastSep = Math.max(trimmed.lastIndexOf("/"), trimmed.lastIndexOf("\\"));
  if (lastSep <= 0) {
    return null;
  }
  const parent = trimmed.slice(0, lastSep);
  const segments = parent.split(/[\\/]+/).filter(Boolean);
  if (segments.length === 0) {
    return null;
  }
  if ((segments[segments.length - 1] ?? "").toLowerCase() === "subagents") {
    return null;
  }
  return parent;
}

/** 从目录行中提取去重后的纯文件 Claude Code 项目迁移候选列表。 */
export function claudeRelocateCandidatesFromRows(
  rows: readonly ConversationSessionRow[],
): ClaudeRelocateCandidate[] {
  const byKey = new Map<string, ClaudeRelocateCandidate>();
  for (const row of rows) {
    if (row.source !== "claude" || !row.file_available) {
      continue;
    }
    const rawProject = row.project?.trim() ?? "";
    if (!rawProject || !isAbsoluteProjectPath(rawProject)) {
      continue;
    }
    const projectPath = stripTrailingSeparators(rawProject);
    const storageDir = extractClaudeStorageDir(row.source_file);
    const key = `${projectPath}::${storageDir ?? ""}`;
    const existing = byKey.get(key);
    if (existing) {
      existing.sessionCount += 1;
    } else {
      byKey.set(key, { projectPath, storageDir, sessionCount: 1 });
    }
  }
  return [...byKey.values()];
}

/** 仅正常项目分组（非草稿/噪声分组）且包含可迁移纯文件 Claude Code 会话时返回 `true`。 */
export function groupHasRelocatableClaudeProject(group: ConversationProjectGroup): boolean {
  if (group.kind !== "project") {
    return false;
  }
  return claudeRelocateCandidatesFromRows(group.rows).length > 0;
}

export type RelocatePathValidationKey =
  | "请输入目标项目绝对路径"
  | "目标路径必须是绝对路径"
  | "目标路径不能包含 .. 路径穿越片段"
  | "目标项目路径不能与源项目路径相同";

/** 预览前对目标项目绝对路径做前置校验；有效返回 `null`，无效返回待翻译的中文提示键。 */
export function validateRelocateTargetPath(
  sourceProjectPath: string,
  targetProjectPath: string,
): RelocatePathValidationKey | null {
  const sourceClean = stripTrailingSeparators(sourceProjectPath.trim());
  const targetTrimmed = targetProjectPath.trim();
  if (!targetTrimmed) {
    return "请输入目标项目绝对路径";
  }
  if (!isAbsoluteProjectPath(targetTrimmed)) {
    return "目标路径必须是绝对路径";
  }
  if (hasParentDirSegment(targetTrimmed)) {
    return "目标路径不能包含 .. 路径穿越片段";
  }
  if (stripTrailingSeparators(targetTrimmed) === sourceClean) {
    return "目标项目路径不能与源项目路径相同";
  }
  return null;
}
