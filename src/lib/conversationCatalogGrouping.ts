import type { ConversationSessionRow } from "../types";
import { projectLabel } from "./format";

export type CatalogViewMode = "list" | "grouped";
export type ProjectGroupKind = "project" | "draft" | "other";

export const GROUPED_CATALOG_PAGE_SIZE = 200;
export const DRAFT_GROUP_KEY = "__draft__";
export const OTHER_GROUP_KEY = "__other__";

export type ConversationProjectGroup = {
  key: string;
  kind: ProjectGroupKind;
  /** 仅 `kind === "project"` 时为项目短名，其余由视图层按 `kind` 呈现本地化标题。 */
  label: string;
  /** 规范主仓库完整路径（仅 `kind === "project"` 非空）。 */
  path: string;
  rows: ConversationSessionRow[];
  totalTokens: number;
  latestAt: string;
  defaultExpanded: boolean;
};

const POSIX_ROOT_SEGMENTS = new Set([
  "users",
  "home",
  "root",
  "var",
  "private",
  "etc",
  "usr",
  "opt",
  "bin",
  "sbin",
  "lib",
  "dev",
  "proc",
  "sys",
  "run",
  "mnt",
  "media",
  "srv",
  "system",
  "library",
  "applications",
  "volumes",
]);

const WINDOWS_ROOT_SEGMENTS = new Set([
  "users",
  "windows",
  "program files",
  "program files (x86)",
  "programdata",
  "temp",
  "tmp",
]);

const DRAFT_EXACT_SEGMENTS = new Set([
  "scratch",
  "scratchpad",
  "draft",
  "drafts",
  "scratch-workspace",
  "scratch_workspace",
  "scratch-workspaces",
  "scratch_workspaces",
  "draft-workspace",
  "draft_workspace",
  "draft-workspaces",
  "draft_workspaces",
  "untitled-workspace",
  "草稿",
  "草稿会话",
  "草稿工作区",
]);

type ParsedPath =
  | { kind: "empty" }
  | { kind: "tilde"; segments: string[] }
  | { kind: "windows"; drive: string; segments: string[] }
  | { kind: "wsl"; segments: string[] }
  | { kind: "unc"; segments: string[] }
  | { kind: "posix"; segments: string[] }
  | { kind: "relative"; segments: string[] };

function parseCrossPlatformPath(raw: string): ParsedPath {
  const trimmed = raw.trim();
  if (!trimmed) {
    return { kind: "empty" };
  }
  const slashed = trimmed.replaceAll("\\", "/");
  if (slashed === "~" || slashed.startsWith("~/")) {
    const rest = slashed.slice(1).split("/").filter(Boolean);
    return { kind: "tilde", segments: rest };
  }
  const winDrive = /^([a-zA-Z]):(?:\/(.*))?$/.exec(slashed);
  if (winDrive) {
    const drive = (winDrive[1] ?? "").toLowerCase();
    const rest = (winDrive[2] ?? "").split("/").filter(Boolean);
    return { kind: "windows", drive, segments: rest };
  }
  const wsl = /^\/\/wsl(?:\.localhost|\$)\/[^/]+(?:\/(.*))?$/i.exec(slashed);
  if (wsl) {
    const rest = (wsl[1] ?? "").split("/").filter(Boolean);
    return { kind: "wsl", segments: rest };
  }
  if (slashed.startsWith("//")) {
    const rest = slashed.slice(2).split("/").filter(Boolean);
    return { kind: "unc", segments: rest };
  }
  if (slashed.startsWith("/")) {
    const rest = slashed.split("/").filter(Boolean);
    return { kind: "posix", segments: rest };
  }
  const rest = slashed.split("/").filter(Boolean);
  return { kind: "relative", segments: rest };
}

function isDraftSegments(segments: readonly string[]): boolean {
  if (segments.length === 0) {
    return false;
  }
  const lower = segments.map((segment) => segment.toLowerCase());
  for (let i = 0; i < lower.length; i += 1) {
    const segment = lower[i] ?? "";
    if (DRAFT_EXACT_SEGMENTS.has(segment)) {
      return true;
    }
    if (segment === "playground" && i > 0 && lower[i - 1] === "antigravity") {
      return true;
    }
  }
  const leaf = lower[lower.length - 1] ?? "";
  return (
    leaf.startsWith("scratch-") ||
    leaf.startsWith("scratch_") ||
    leaf.startsWith("draft-") ||
    leaf.startsWith("draft_")
  );
}

function isPosixTempOrRootOrDotHome(segments: readonly string[]): boolean {
  if (segments.length === 0) {
    return true;
  }
  const lower = segments.map((segment) => segment.toLowerCase());
  const first = lower[0] ?? "";
  const second = lower[1] ?? "";
  const third = lower[2] ?? "";

  // System root directories
  if (segments.length === 1 && POSIX_ROOT_SEGMENTS.has(first)) {
    return true;
  }
  if (first === "private" && segments.length === 2 && (second === "var" || second === "etc")) {
    return true;
  }

  // Temp directories: /tmp, /private/tmp, /var/tmp, /private/var/tmp, /var/folders, /private/var/folders, /dev/shm
  if (first === "tmp") {
    return true;
  }
  if (first === "private" && second === "tmp") {
    return true;
  }
  if (first === "var" && (second === "tmp" || second === "folders")) {
    return true;
  }
  if (first === "private" && second === "var" && (third === "tmp" || third === "folders")) {
    return true;
  }
  if (first === "dev" && second === "shm") {
    return true;
  }
  for (let i = 0; i + 2 < lower.length; i += 1) {
    if (lower[i] === "appdata" && lower[i + 1] === "local" && lower[i + 2] === "temp") {
      return true;
    }
  }

  // $HOME/.* hidden directories: /Users/<user>/.*, /home/<user>/.*, /root/.*
  if ((first === "users" || first === "home") && segments.length >= 3) {
    const underHome = segments[2] ?? "";
    if (underHome.startsWith(".")) {
      return true;
    }
  }
  if (first === "root" && segments.length >= 2) {
    const underRoot = segments[1] ?? "";
    if (underRoot.startsWith(".")) {
      return true;
    }
  }

  return false;
}

function isWindowsTempOrRootOrDotHome(segments: readonly string[]): boolean {
  if (segments.length === 0) {
    return true;
  }
  const lower = segments.map((segment) => segment.toLowerCase());
  const first = lower[0] ?? "";
  const second = lower[1] ?? "";

  // System roots and top-level temp folders
  if (segments.length === 1 && WINDOWS_ROOT_SEGMENTS.has(first)) {
    return true;
  }
  if (first === "temp" || first === "tmp") {
    return true;
  }
  if (first === "windows" && (segments.length === 1 || second === "temp" || second === "system32")) {
    return true;
  }

  // AppData/Local/Temp (anywhere under Users/<user>/AppData/Local/Temp or standalone AppData/Local/Temp)
  for (let i = 0; i + 2 < lower.length; i += 1) {
    if (lower[i] === "appdata" && lower[i + 1] === "local" && lower[i + 2] === "temp") {
      return true;
    }
  }

  // $HOME/.* under C:\Users\<user>\.<dir>
  if (first === "users" && segments.length >= 3) {
    const underHome = segments[2] ?? "";
    if (underHome.startsWith(".")) {
      return true;
    }
  }

  return false;
}

/**
 * 将规范主仓库路径划分为三类：正常项目（`project`）、临时草稿工作区（`draft`）或噪声目录（`other`）。
 * 优先识别草稿工作区，使位于临时目录或隐藏目录下的 scratch/draft 仍单列在「草稿会话」。
 */
export function classifyProjectPath(rawPath: string): ProjectGroupKind {
  const parsed = parseCrossPlatformPath(rawPath);
  if (parsed.kind === "empty") {
    return "other";
  }
  if (parsed.kind === "relative") {
    if (
      parsed.segments.length === 0 ||
      parsed.segments.every((segment) => segment === "." || segment === "..")
    ) {
      return "other";
    }
    return isDraftSegments(parsed.segments) ? "draft" : "project";
  }
  if (isDraftSegments(parsed.segments)) {
    return "draft";
  }
  if (parsed.kind === "tilde") {
    if (parsed.segments.length === 0 || (parsed.segments[0] ?? "").startsWith(".")) {
      return "other";
    }
    return "project";
  }
  if (parsed.kind === "windows") {
    return isWindowsTempOrRootOrDotHome(parsed.segments) ? "other" : "project";
  }
  if (parsed.kind === "posix" || parsed.kind === "wsl") {
    return isPosixTempOrRootOrDotHome(parsed.segments) ? "other" : "project";
  }
  return parsed.segments.length === 0 ? "other" : "project";
}

/** 规范化项目分组键：去尾部斜杠；Windows 路径统一盘符与分隔符并大小写无关聚合。 */
export function normalizeProjectGroupKey(rawPath: string): string {
  const trimmed = rawPath.trim();
  if (!trimmed) {
    return "";
  }
  const parsed = parseCrossPlatformPath(trimmed);
  if (parsed.kind === "windows") {
    return `${parsed.drive}:/${parsed.segments.join("/")}`.toLowerCase();
  }
  if (parsed.kind === "posix") {
    return parsed.segments.length === 0 ? "/" : `/${parsed.segments.join("/")}`;
  }
  if (parsed.kind === "tilde") {
    return parsed.segments.length === 0 ? "~" : `~/${parsed.segments.join("/")}`;
  }
  return trimmed.replace(/[\\/]+$/, "") || trimmed;
}

function rowTimestamp(row: ConversationSessionRow): string {
  return row.ended_at || row.started_at || "";
}

function compareTimestampDesc(left: string, right: string): number {
  if (left === right) {
    return 0;
  }
  if (!left) {
    return 1;
  }
  if (!right) {
    return -1;
  }
  const leftMs = Date.parse(left);
  const rightMs = Date.parse(right);
  if (!Number.isNaN(leftMs) && !Number.isNaN(rightMs) && leftMs !== rightMs) {
    return rightMs - leftMs;
  }
  return right.localeCompare(left);
}

function pickLatest(current: string, candidate: string): string {
  if (!candidate) {
    return current;
  }
  if (!current) {
    return candidate;
  }
  return compareTimestampDesc(candidate, current) < 0 ? candidate : current;
}

function createGroup(
  key: string,
  kind: ProjectGroupKind,
  label: string,
  path: string,
  defaultExpanded: boolean,
): ConversationProjectGroup {
  return { key, kind, label, path, rows: [], totalTokens: 0, latestAt: "", defaultExpanded };
}

function appendRowToGroup(
  group: ConversationProjectGroup,
  row: ConversationSessionRow,
  timestamp: string,
): void {
  group.rows.push(row);
  group.totalTokens += row.total_tokens;
  group.latestAt = pickLatest(group.latestAt, timestamp);
}

export function groupCatalogRowsByProject(
  rows: readonly ConversationSessionRow[],
): ConversationProjectGroup[] {
  const projectMap = new Map<string, ConversationProjectGroup>();
  let draftGroup: ConversationProjectGroup | null = null;
  let otherGroup: ConversationProjectGroup | null = null;

  for (const row of rows) {
    const rawPath = row.canonical_project?.trim() || row.project?.trim() || "";
    const kind = classifyProjectPath(rawPath);
    const ts = rowTimestamp(row);

    if (kind === "draft") {
      draftGroup ??= createGroup(DRAFT_GROUP_KEY, "draft", "", "", true);
      appendRowToGroup(draftGroup, row, ts);
      continue;
    }
    if (kind === "other") {
      otherGroup ??= createGroup(OTHER_GROUP_KEY, "other", "", "", false);
      appendRowToGroup(otherGroup, row, ts);
      continue;
    }

    const key = normalizeProjectGroupKey(rawPath);
    let group = projectMap.get(key);
    if (!group) {
      const displayPath = rawPath.replace(/[\\/]+$/, "") || rawPath;
      group = createGroup(key, "project", projectLabel(displayPath), displayPath, true);
      projectMap.set(key, group);
    }
    appendRowToGroup(group, row, ts);
  }

  const result = [...projectMap.values()].sort((left, right) => {
    const byTime = compareTimestampDesc(left.latestAt, right.latestAt);
    return byTime !== 0 ? byTime : left.path.localeCompare(right.path);
  });
  if (draftGroup) {
    result.push(draftGroup);
  }
  if (otherGroup) {
    result.push(otherGroup);
  }
  return result;
}

/** 搜索命中时自动展开对应分组（除非用户在当前搜索词下手动收起）；无搜索时沿用用户手动状态或默认展开态。 */
export function isProjectGroupExpanded(
  group: Pick<ConversationProjectGroup, "key" | "defaultExpanded">,
  searching: boolean,
  manualOverrides: Readonly<Record<string, boolean>>,
  searchOverrides: Readonly<Record<string, boolean>>,
): boolean {
  if (searching) {
    return searchOverrides[group.key] ?? true;
  }
  return manualOverrides[group.key] ?? group.defaultExpanded;
}
