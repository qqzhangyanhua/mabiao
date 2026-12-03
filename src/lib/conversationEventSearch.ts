import type { ConversationEventCategory } from "../types";
import { t } from "../i18n/index";

export type EventCategoryOption = {
  value: ConversationEventCategory;
  label: string;
};

export const CONVERSATION_EVENT_CATEGORY_OPTIONS: readonly EventCategoryOption[] = [
  { value: "all", label: "全部" },
  { value: "user", label: "提问" },
  { value: "assistant", label: "回复与思考" },
  { value: "tool", label: "工具" },
  { value: "error", label: "错误" },
];

export function stepSearchHitIndex(currentIndex: number, total: number, delta: 1 | -1): number {
  if (total <= 0) {
    return -1;
  }
  if (currentIndex < 0 || currentIndex >= total) {
    return delta === 1 ? 0 : total - 1;
  }
  return (((currentIndex + delta) % total) + total) % total;
}

export function formatSearchHitPosition(index: number, total: number): string {
  if (total <= 0 || index < 0) {
    return "0 / 0";
  }
  return `${Math.min(index + 1, total)} / ${total}`;
}

export function formatEventCountLabel(
  eventCount: number,
  category: ConversationEventCategory,
  filteredTotal: number | null,
): string {
  if (category === "all") {
    return t("{v0} 条事件", { v0: eventCount });
  }
  if (filteredTotal === null) {
    return t("… / {v0} 条事件", { v0: eventCount });
  }
  return t("{v0} / {v1} 条事件", { v0: filteredTotal, v1: eventCount });
}

export function isFindInPageShortcut(
  event: Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "altKey">,
): boolean {
  return (event.metaKey || event.ctrlKey) && !event.altKey && event.key.toLowerCase() === "f";
}

export function emptyCategoryCopy(category: ConversationEventCategory): {
  title: string;
  hint: string;
} {
  if (category === "all") {
    return {
      title: t("这条会话暂无事件"),
      hint: t("当前会话没有可展示的语义事件。"),
    };
  }
  return {
    title: t("当前类别暂无事件"),
    hint: t("切换其它事件类别或回到「全部」查看完整事件。"),
  };
}
