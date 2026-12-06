import type {
  ConversationAttachment,
  ConversationEvent,
  ConversationEventActor,
  ConversationEventCapabilityStatus,
  ConversationEventKind,
  ConversationPromptOrigin,
} from "../types";
import { t } from "../i18n/index";

export const EVENT_LABELS: Record<ConversationEventKind, string> = {
  message: "消息",
  plan: "计划",
  tool_call: "工具调用",
  tool_result: "工具结果",
  model_change: "模型切换",
  error: "错误",
  system_status: "系统状态",
  unadapted: "尚未适配",
};

const ACTOR_LABELS: Record<ConversationEventActor, string> = {
  user: "用户",
  assistant: "助手",
  tool: "工具",
};

const CAPABILITY_STATUS_LABELS: Record<ConversationEventCapabilityStatus, string> = {
  complete: "完整",
  missing_timestamp: "时间缺失",
  unadapted: "尚未适配",
  unadapted_missing_timestamp: "尚未适配、时间缺失",
};

const PROMPT_ORIGIN_LABELS: Record<ConversationPromptOrigin, string> = {
  meta: "程序注入",
  system_reminder: "系统提醒",
  task_notification: "后台任务通知",
  command_output: "命令输出",
  automation: "自动化触发",
};

export function actorLabel(actor: ConversationEventActor): string {
  return t(ACTOR_LABELS[actor]);
}

/** 用户侧输入的非人工来由；人写的提示返回 null。未知取值（新后端）按「程序注入」显示。 */
export function promptOriginLabel(origin: ConversationPromptOrigin | undefined): string | null {
  if (!origin) {
    return null;
  }
  return t(PROMPT_ORIGIN_LABELS[origin] ?? PROMPT_ORIGIN_LABELS.meta);
}

export function capabilityStatusLabel(status: ConversationEventCapabilityStatus): string {
  return t(CAPABILITY_STATUS_LABELS[status]);
}

export function hasEventDetails(details: unknown): boolean {
  if (details == null) {
    return false;
  }
  if (Array.isArray(details)) {
    return details.length > 0;
  }
  if (typeof details === "object") {
    return Object.keys(details).length > 0;
  }
  return true;
}

export function prettyDetails(details: unknown): string {
  try {
    return JSON.stringify(details, null, 2) ?? String(details);
  } catch {
    return String(details);
  }
}

export function formatAttachmentBytes(bytes: number | null): string {
  if (bytes === null) {
    return t("大小未知");
  }
  if (bytes < 1024) {
    return `${bytes} B`;
  }
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unit = units[0];
  for (let index = 1; value >= 1024 && index < units.length; index += 1) {
    value /= 1024;
    unit = units[index];
  }
  return `${value >= 10 ? value.toFixed(0) : value.toFixed(1)} ${unit}`;
}

export function attachmentStatusText(attachment: ConversationAttachment): string {
  if (attachment.status === "missing") {
    return t("原附件已不存在");
  }
  if (attachment.status === "unsupported") {
    return t("无法在应用内加载");
  }
  return attachment.status === "embedded" ? t("已嵌入") : t("可用");
}

export function attachmentSignature(attachment: ConversationAttachment): string {
  return `${attachment.kind}\u0000${attachment.status}\u0000${attachment.original_path}\u0000${attachment.size_bytes ?? ""}`;
}

export function attachmentRequestKey(attachment: ConversationAttachment): string {
  return `${attachment.id}\u0000${attachmentSignature(attachment)}`;
}

export type ConversationTimelineGroup =
  | { type: "event"; event: ConversationEvent }
  | { type: "unadapted"; events: ConversationEvent[] };

export function groupTimelineEvents(
  events: ConversationEvent[],
): ConversationTimelineGroup[] {
  const groups: ConversationTimelineGroup[] = [];
  const unadapted: ConversationEvent[] = [];
  for (const event of events) {
    if (event.kind === "unadapted") {
      unadapted.push(event);
      continue;
    }
    groups.push({ type: "event", event });
  }
  if (unadapted.length > 0) {
    groups.push({ type: "unadapted", events: unadapted });
  }
  return groups;
}

const COMPACTION_EVENT_NAMES = new Set([
  "compression",
  "compaction",
  "compacted",
  "context_compacted",
  "compaction_state",
  "auto_compact_started",
  "auto_compact_completed",
  "compaction_checkpoint",
]);

export function isCompactionBoundary(event: ConversationEvent): boolean {
  return (
    event.kind === "system_status" &&
    event.name != null &&
    COMPACTION_EVENT_NAMES.has(event.name)
  );
}

export function compactionBoundaryLabel(event: ConversationEvent): string {
  const text = event.text?.trim();
  return text ? text : t("上下文已压缩");
}

export function unadaptedGroupLabel(events: ConversationEvent[]): string {
  const names = [
    ...new Set(events.map((event) => event.name).filter((name): name is string => Boolean(name))),
  ];
  const countLabel = t("{v0} 条尚未适配", { v0: events.length });
  if (names.length === 0) {
    return countLabel;
  }
  const shown = names.slice(0, 3).join(" / ");
  return names.length > 3 ? t("{v0} · {v1} 等", { v0: countLabel, v1: shown }) : `${countLabel} · ${shown}`;
}
