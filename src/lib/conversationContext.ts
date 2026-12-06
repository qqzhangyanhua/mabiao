import type {
  ConversationContextFirstUse,
  ConversationContextInjectionStatus,
  ConversationContextItem,
  ConversationContextKind,
  ConversationContextLayer,
  ConversationContextLoadMode,
  ConversationContextManifest,
} from "../types";
import { appCopy } from "./appCopy";
import { formatClock, formatTokens } from "./format";
import { t } from "../i18n/index";

/** 与 `work_notes::estimate::CHARS_PER_TOKEN` 同口径。 */
export const CHARS_PER_TOKEN = 4;

export const CONTEXT_LAYER_TITLE: Record<ConversationContextLayer, string> = {
  injected: "已注入",
  observed: "会话内已观测",
  on_disk_possible: "可能生效 / 磁盘存在",
};

export const CONTEXT_LAYER_HINT: Record<ConversationContextLayer, string> = {
  injected: "来自本会话首轮注入快照，不是磁盘扫描。",
  observed: "只来自本会话 transcript / 事件索引，不是注入证明。",
  on_disk_possible: "磁盘存在，可能生效，不是本轮一定进了上下文。",
};

export const CONTEXT_LAYER_BADGE: Record<ConversationContextLayer, string> = {
  injected: "已注入",
  observed: "已观测",
  on_disk_possible: "可能生效 / 磁盘存在",
};

export const CHANGED_AFTER_SESSION_NOTE = "会话后已改动，当时内容可能不同";

export const NO_INJECTION_SNAPSHOT_NOTE = "该来源未落盘首轮注入快照";


const KIND_LABELS: Record<ConversationContextKind, string> = {
  tool: "工具",
  system_status: "系统状态",
  error: "错误",
  skill: "Skill",
  instruction: "指令",
  rule: "规则",
  mcp_server: "MCP",
};

const INJECTION_STATUS_LABELS: Record<ConversationContextInjectionStatus, string> = {
  connected: "已连上",
  failed: "连接失败",
  auth_required: "需鉴权",
  disabled: "已禁用",
};

const SCOPE_LABELS: Record<string, string> = {
  user: "用户级",
  project: "项目级",
  grok: "Grok",
  "grok-project": "Grok 项目级",
  claude: "Claude",
  cursor: "Cursor",
  "cursor-project": "Cursor 项目级",
  mcp_json: ".mcp.json",
  config: "配置 paths",
  editor_builtin: "编辑器内置",
};

const LOAD_MODE_LABELS: Record<ConversationContextLoadMode, string> = {
  always: "常驻",
  on_match: "路径命中",
  on_demand: "按需",
  manual: "手动",
  observed: "已观测",
};

export function charsToTokens(chars: number): number {
  return Math.ceil(chars / CHARS_PER_TOKEN);
}

export function contextKindLabel(kind: ConversationContextKind): string {
  return t(KIND_LABELS[kind]);
}

export function contextLayerItems(
  manifest: ConversationContextManifest,
  layer: ConversationContextLayer,
): ConversationContextItem[] {
  return manifest.items.filter((item) => item.layer === layer);
}

export function isUnusedInstall(item: ConversationContextItem): boolean {
  return item.is_unused_install === true;
}

export function contextItemExpandable(item: ConversationContextItem): boolean {
  return (
    item.layer === "injected" &&
    item.id !== "unrecognized" &&
    (item.kind === "instruction" || item.kind === "rule" || item.kind === "skill")
  );
}

export function contextLayerNote(
  manifest: ConversationContextManifest,
  layer: ConversationContextLayer,
): string | null | undefined {
  if (layer === "injected") {
    return copyNote(manifest.injected_note);
  }
  if (layer === "observed") {
    return copyNote(manifest.observed_note);
  }
  return copyNote(manifest.on_disk_note);
}

function copyNote(note: string | null | undefined): string | null | undefined {
  return note == null ? note : appCopy(note);
}

export function contextLacksInjectionSnapshot(manifest: ConversationContextManifest): boolean {
  return (manifest.injected_note ?? "").includes(NO_INJECTION_SNAPSHOT_NOTE);
}

export function contextManifestSummary(manifest: ConversationContextManifest): string {
  const injected = contextLayerItems(manifest, "injected").length;
  const observed = contextLayerItems(manifest, "observed").length;
  const possible = contextLayerItems(manifest, "on_disk_possible").filter(
    (item) => !isUnusedInstall(item),
  ).length;
  const injectedLabel = contextLacksInjectionSnapshot(manifest)
    ? t("无注入快照")
    : contextMetricsFromCache(manifest)
      ? t("已注入 {v0}（缓存）", { v0: injected })
      : contextHasInjectedSnapshot(manifest)
        ? t("已注入 {v0}", { v0: injected })
        : t("快照已过期");
  return t("{v0} · 已观测 {v1} · 可能生效 {v2}", { v0: injectedLabel, v1: observed, v2: possible });
}

export function contextHasInjectedSnapshot(manifest: ConversationContextManifest): boolean {
  return manifest.has_injected_snapshot !== false;
}

export function contextMetricsFromCache(manifest: ConversationContextManifest): boolean {
  return manifest.metrics_from_cache === true;
}

export function contextInjectedDegraded(
  layer: ConversationContextLayer,
  manifest: ConversationContextManifest,
): boolean {
  return (
    layer === "injected" &&
    !contextHasInjectedSnapshot(manifest) &&
    !contextLacksInjectionSnapshot(manifest)
  );
}

export function contextLayerTitle(
  layer: ConversationContextLayer,
  manifest: ConversationContextManifest,
): string {
  if (layer === "injected" && contextLacksInjectionSnapshot(manifest)) {
    return t("无注入快照");
  }
  if (contextInjectedDegraded(layer, manifest)) {
    return t("注入快照已过期");
  }
  if (layer === "injected" && contextMetricsFromCache(manifest)) {
    return t("已注入（缓存）");
  }
  return t(CONTEXT_LAYER_TITLE[layer]);
}

export function contextLayerBadge(
  layer: ConversationContextLayer,
  manifest: ConversationContextManifest,
): string {
  if (layer === "injected" && contextLacksInjectionSnapshot(manifest)) {
    return t("无快照");
  }
  if (contextInjectedDegraded(layer, manifest)) {
    return t("已过期");
  }
  if (layer === "injected" && contextMetricsFromCache(manifest)) {
    return t("缓存");
  }
  return t(CONTEXT_LAYER_BADGE[layer]);
}

export function contextLayerHint(
  layer: ConversationContextLayer,
  manifest: ConversationContextManifest,
): string {
  if (layer === "injected" && contextLacksInjectionSnapshot(manifest)) {
    return t("该来源没有把首轮注入清单落盘。下列磁盘条目只表示可能生效。");
  }
  if (contextInjectedDegraded(layer, manifest)) {
    return t("Cursor 只保留约 40 天会话存储。没有首轮注入快照，当前内容为按当前磁盘状态重建。");
  }
  if (layer === "injected" && contextMetricsFromCache(manifest)) {
    return t("注入快照已不在源文件里。下列条目名与体积来自缓存的度量结果。");
  }
  return t(CONTEXT_LAYER_HINT[layer]);
}


export function contextCompletenessNote(manifest: ConversationContextManifest): string | null {
  const note = manifest.completeness_note?.trim();
  return note ? appCopy(note) : null;
}

export function formatContextVolume(chars: number, estimated = false): string {
  const body = t("约 {v0} tok", { v0: formatTokens(charsToTokens(chars)) });
  return estimated ? t("估算{v0}", { v0: body }) : body;
}


export function contextItemMetaText(
  item: ConversationContextItem,
  options?: { volumeIsEstimate?: boolean },
): string | null {
  const meta = item.meta;
  const parts: string[] = [];
  if (item.is_noise) {
    parts.push(t("噪音"));
  }
  if (item.layer === "on_disk_possible" && item.load_mode) {
    parts.push(t(LOAD_MODE_LABELS[item.load_mode]));
  }
  if (item.injection_status && item.injection_status !== "connected") {
    parts.push(t(INJECTION_STATUS_LABELS[item.injection_status]));
  }
  if (isDisconnectedMcp(item)) {
    parts.push(t("不占 token"));
  }
  const callCount = meta ? readFiniteNumber(meta.call_count) : null;
  if (callCount !== null) {
    parts.push(t("{v0} 次", { v0: callCount }));
  }
  const toolCount = meta ? readFiniteNumber(meta.tool_count) : null;
  if (toolCount !== null) {
    parts.push(t("{v0} 个工具", { v0: toolCount }));
  }
  const charCount = readFiniteNumber(item.char_count);
  if (charCount !== null) {
    parts.push(formatContextVolume(charCount, options?.volumeIsEstimate === true));
  } else {
    const byteSize = meta ? readFiniteNumber(meta.byte_size) : null;
    if (byteSize !== null) {
      parts.push(`${byteSize} B`);
    }
  }
  const errorType = meta ? readString(meta.error_type) : null;
  if (errorType && item.injection_status !== "auth_required") {
    parts.push(errorType);
  }
  const modifiedAt = meta ? readString(meta.modified_at) : null;
  if (modifiedAt) {
    parts.push(formatClock(modifiedAt));
  }
  if (meta?.changed_after_session === true) {
    parts.push(t(CHANGED_AFTER_SESSION_NOTE));
  }
  const scope = meta ? readString(meta.config_scope) : null;
  if (scope) {
    parts.push(t(SCOPE_LABELS[scope]) ?? scope);
  }
  if (meta?.disabled === true) {
    parts.push(t("已禁用"));
  }
  return parts.length > 0 ? parts.join(" · ") : null;
}

export function contextItemCharText(item: ConversationContextItem): string | null {
  const charCount = readFiniteNumber(item.char_count);
  if (charCount === null) {
    return null;
  }
  return t("{v0} 字符", { v0: charCount.toLocaleString("zh-CN") });
}

function readFiniteNumber(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function readString(value: unknown): string | null {
  return typeof value === "string" && value.trim() ? value : null;
}

export function contextForbiddenCopy(text: string, layer: ConversationContextLayer): boolean {
  if (layer === "injected") {
    return false;
  }
  return text.includes(t("已注入"));
}

export function contextMcpInitSummary(
  manifest: ConversationContextManifest,
): string | null {
  const summary = manifest.mcp_init_summary?.trim();
  return summary ? appCopy(summary) : null;
}

export function isDisconnectedMcp(item: ConversationContextItem): boolean {
  return (
    item.kind === "mcp_server" &&
    item.injection_status != null &&
    item.injection_status !== "connected"
  );
}

export function isEditorBuiltin(item: ConversationContextItem): boolean {
  return (
    item.id.startsWith("editor_builtin:") ||
    readString(item.meta?.config_scope) === "editor_builtin"
  );
}

export function contextItemsTokenSummary(
  items: ConversationContextItem[],
  volumeIsEstimate = false,
): string | null {
  const chars = items.reduce((sum, item) => {
    const count = readFiniteNumber(item.char_count);
    return count === null ? sum : sum + count;
  }, 0);
  if (chars <= 0) {
    return null;
  }
  return formatContextVolume(chars, volumeIsEstimate);
}

export function partitionContextItems(items: ConversationContextItem[]): {
  primary: ConversationContextItem[];
  unusedInstalls: ConversationContextItem[];
  editorBuiltin: ConversationContextItem[];
  disconnectedMcp: ConversationContextItem[];
} {
  const disconnectedMcp = items.filter(isDisconnectedMcp);
  const rest = items.filter((item) => !isDisconnectedMcp(item));
  const editorBuiltin = rest.filter(isEditorBuiltin);
  const unusedInstalls = rest.filter(
    (item) => isUnusedInstall(item) && !isEditorBuiltin(item),
  );
  const primary = rest.filter((item) => !isEditorBuiltin(item) && !isUnusedInstall(item));
  return { primary, unusedInstalls, editorBuiltin, disconnectedMcp };
}

export function contextItemKey(
  layer: ConversationContextLayer,
  kind: ConversationContextKind,
  id: string,
): string {
  return `${layer}:${kind}:${id}`;
}

export function firstUseItemKey(marker: ConversationContextFirstUse): string {
  return contextItemKey(marker.item_layer, marker.item_kind, marker.item_id);
}

export function firstUseMarkerText(marker: ConversationContextFirstUse): string {
  return t("本轮引入 {v0}", { v0: t(marker.label) });
}
