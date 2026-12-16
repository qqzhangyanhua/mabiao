import type {
  GlobalInstructionDto,
  GlobalInstructionFile,
  GlobalInstructionSourceRow,
  InstructionCheckupFinding,
} from "../types";
import { isIdleSource } from "./instructionAccess";

export type InstructionTab = "files" | "checkup" | "analysis";
export type InstructionFilterMode = "all" | "loaded" | "attention" | "idle";

export type InstructionSummary = {
  totalSources: number;
  loadedSources: number;
  loadedFiles: number;
  totalLoadedBytes: number;
  findingsTotal: number;
  urgentFindings: number;
  memoryRepos: number;
  dirtyCount: number;
};

export type InstructionBudget = {
  unit: "lines" | "bytes";
  used: number;
  limit: number;
  status: "ok" | "near" | "over";
  scope: "file" | "source";
};

export type CheckupTarget =
  | { kind: "file"; source: string; id: string; isIdle: boolean }
  | { kind: "source"; source: string; isIdle: boolean }
  | { kind: "memory"; displayPath: string };

export type SnippetPart = {
  text: string;
  hit: boolean;
};

const CODEX_BYTE_LIMIT = 32 * 1024;
const DSH_BYTE_LIMIT = 65_536;
const CLAUDE_LINE_LIMIT = 200;
const CLAUDE_LINE_NEAR = 160;
const encoder = new TextEncoder();

export function instructionFileId(
  source: string,
  file: Pick<GlobalInstructionFile, "display_path">,
): string {
  return `${source}:${file.display_path}`;
}

export function countLines(text: string): number {
  if (!text) {
    return 0;
  }
  const normalized = text.endsWith("\n") ? text.slice(0, -1) : text;
  if (!normalized) {
    return 1;
  }
  return normalized.split("\n").length;
}

export function utf8ByteLength(text: string): number {
  return encoder.encode(text).length;
}

export function sourceLoadedStats(row: GlobalInstructionSourceRow): {
  loadedFiles: number;
  loadedBytes: number;
} {
  let loadedFiles = 0;
  let loadedBytes = 0;
  for (const file of row.files) {
    if (file.kind === "file" && file.load_status === "loaded") {
      loadedFiles += 1;
      loadedBytes += file.byte_size;
    }
  }
  return { loadedFiles, loadedBytes };
}

export function otherLoadedBytesInSource(
  row: GlobalInstructionSourceRow,
  currentDisplayPath: string,
): number {
  let total = 0;
  for (const file of row.files) {
    if (
      file.kind === "file" &&
      file.load_status === "loaded" &&
      file.display_path !== currentDisplayPath
    ) {
      total += file.byte_size;
    }
  }
  return total;
}

export function fileBudget(
  source: string,
  draft: string,
  otherLoadedBytes: number,
  isLoadedFile: boolean,
): InstructionBudget | null {
  if (source === "claude") {
    const used = countLines(draft);
    const status =
      used > CLAUDE_LINE_LIMIT ? "over" : used >= CLAUDE_LINE_NEAR ? "near" : "ok";
    return { unit: "lines", used, limit: CLAUDE_LINE_LIMIT, status, scope: "file" };
  }
  const byteLimit =
    source === "codex" ? CODEX_BYTE_LIMIT : source === "dsh" ? DSH_BYTE_LIMIT : null;
  if (byteLimit === null) {
    return null;
  }
  const draftBytes = utf8ByteLength(draft);
  const used = isLoadedFile ? otherLoadedBytes + draftBytes : draftBytes;
  const status =
    used > byteLimit ? "over" : used * 5 >= byteLimit * 4 ? "near" : "ok";
  return {
    unit: "bytes",
    used,
    limit: byteLimit,
    status,
    scope: isLoadedFile ? "source" : "file",
  };
}

export function summarizeInstructions(
  data: GlobalInstructionDto,
  drafts: Record<string, string>,
): InstructionSummary {
  let loadedSources = 0;
  let loadedFiles = 0;
  let totalLoadedBytes = 0;

  for (const row of data.sources) {
    const stats = sourceLoadedStats(row);
    if (stats.loadedFiles > 0) {
      loadedSources += 1;
      loadedFiles += stats.loadedFiles;
      totalLoadedBytes += stats.loadedBytes;
    }
  }

  let urgentFindings = 0;
  for (const finding of data.findings) {
    if (finding.severity === "critical" || finding.severity === "high") {
      urgentFindings += 1;
    }
  }

  return {
    totalSources: data.sources.length,
    loadedSources,
    loadedFiles,
    totalLoadedBytes,
    findingsTotal: data.findings.length,
    urgentFindings,
    memoryRepos: data.claude_memories.length,
    dirtyCount: Object.keys(drafts).length,
  };
}

export function filterInstructionSources(
  sources: GlobalInstructionSourceRow[],
  query: string,
  mode: InstructionFilterMode,
  findings: InstructionCheckupFinding[],
): {
  active: GlobalInstructionSourceRow[];
  idle: GlobalInstructionSourceRow[];
} {
  const needle = query.trim().toLowerCase();
  const findingSources = new Set(findings.map((f) => f.source));
  const findingPaths = new Set(
    findings
      .filter((f) => f.display_path.length > 0)
      .map((f) => `${f.source}:${f.display_path}`),
  );

  const active: GlobalInstructionSourceRow[] = [];
  const idle: GlobalInstructionSourceRow[] = [];

  for (const row of sources) {
    const rowIsIdle = isIdleSource(row);
    const sourceMatches =
      needle.length === 0 ||
      row.application.toLowerCase().includes(needle) ||
      row.source.toLowerCase().includes(needle);

    const matchedFiles = row.files.filter((file) => {
      if (!sourceMatches && !fileMatchesQuery(file, needle)) {
        return false;
      }
      if (mode === "loaded") {
        return file.load_status === "loaded";
      }
      if (mode === "attention") {
        return (
          file.load_status === "present_unloaded" ||
          file.load_status === "locally_invisible" ||
          file.error !== null ||
          findingPaths.has(`${row.source}:${file.display_path}`) ||
          (findingSources.has(row.source) && file.load_status === "loaded")
        );
      }
      if (mode === "idle") {
        return rowIsIdle;
      }
      return true;
    });

    if (matchedFiles.length === 0) {
      continue;
    }
    const nextRow: GlobalInstructionSourceRow = { ...row, files: matchedFiles };
    if (rowIsIdle) {
      if (mode === "all" || mode === "idle") {
        idle.push(nextRow);
      }
    } else if (mode !== "idle") {
      active.push(nextRow);
    }
  }

  return { active, idle };
}

function fileMatchesQuery(file: GlobalInstructionFile, needle: string): boolean {
  if (!needle) {
    return true;
  }
  return (
    file.display_path.toLowerCase().includes(needle) ||
    (file.note?.toLowerCase().includes(needle) ?? false) ||
    file.content.toLowerCase().includes(needle)
  );
}

export function findCheckupTarget(
  finding: InstructionCheckupFinding,
  sources: GlobalInstructionSourceRow[],
): CheckupTarget | null {
  if (
    finding.kind === "auto_memory" ||
    finding.display_path.endsWith("MEMORY.md") ||
    finding.display_path.includes("/memory/")
  ) {
    return { kind: "memory", displayPath: finding.display_path };
  }
  if (finding.kind === "orphan_memories") {
    return null;
  }
  const row = sources.find((item) => item.source === finding.source);
  if (!row) {
    return null;
  }
  const rowIsIdle = isIdleSource(row);
  if (finding.display_path) {
    const file = row.files.find((item) => item.display_path === finding.display_path);
    if (file) {
      return {
        kind: "file",
        source: row.source,
        id: instructionFileId(row.source, file),
        isIdle: rowIsIdle,
      };
    }
  }
  return { kind: "source", source: row.source, isIdle: rowIsIdle };
}

export function highlightSnippetParts(snippet: string, keyword: string): SnippetPart[] {
  const needle = keyword.trim();
  if (!needle || !snippet) {
    return [{ text: snippet, hit: false }];
  }
  const lowerSnippet = snippet.toLowerCase();
  const lowerNeedle = needle.toLowerCase();
  const parts: SnippetPart[] = [];
  let cursor = 0;
  while (cursor < snippet.length) {
    const idx = lowerSnippet.indexOf(lowerNeedle, cursor);
    if (idx === -1) {
      parts.push({ text: snippet.slice(cursor), hit: false });
      break;
    }
    if (idx > cursor) {
      parts.push({ text: snippet.slice(cursor, idx), hit: false });
    }
    parts.push({ text: snippet.slice(idx, idx + needle.length), hit: true });
    cursor = idx + needle.length;
  }
  return parts;
}
