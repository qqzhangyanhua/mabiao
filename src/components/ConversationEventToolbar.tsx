import type { KeyboardEvent, RefObject } from "react";
import { Icon } from "../icons";
import {
  CONVERSATION_EVENT_CATEGORY_OPTIONS,
  formatSearchHitPosition,
} from "../lib/conversationEventSearch";
import { formatTurnPosition } from "../lib/conversationTurnNav";
import { consumeEscape } from "../lib/escapeShortcut";
import type { ConversationEventCategory } from "../types";
import type { ConversationTurnNavProps } from "./type";
import { Button } from "./ui/Button";
import { Segmented } from "./ui/Segmented";
import { t } from "../i18n/index";

export function ConversationEventToolbar({
  category,
  onCategoryChange,
  query,
  hasQuery,
  searching,
  error,
  activeIndex,
  totalHits,
  inputRef,
  onQueryChange,
  onPrev,
  onNext,
  onClear,
  turnNav,
}: {
  category: ConversationEventCategory;
  onCategoryChange: (category: ConversationEventCategory) => void;
  query: string;
  hasQuery: boolean;
  searching: boolean;
  error: string | null;
  activeIndex: number;
  totalHits: number;
  inputRef: RefObject<HTMLInputElement | null>;
  onQueryChange: (next: string) => void;
  onPrev: () => void;
  onNext: () => void;
  onClear: () => void;
  turnNav?: ConversationTurnNavProps;
}) {
  function handleKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "Enter" && !event.nativeEvent.isComposing) {
      event.preventDefault();
      if (event.shiftKey) {
        onPrev();
      } else {
        onNext();
      }
      return;
    }
    if (event.key === "Escape") {
      consumeEscape(event);
      if (query.length > 0) {
        onClear();
      } else {
        event.currentTarget.blur();
      }
      return;
    }
    if (
      (event.key === "r" || event.key === "R") &&
      !event.metaKey &&
      !event.ctrlKey &&
      !event.altKey
    ) {
      event.stopPropagation();
    }
  }

  return (
    <div className="conversation-events-toolbar" role="toolbar" aria-label={t("事件筛选与搜索")}>
      <Segmented
        value={category}
        options={CONVERSATION_EVENT_CATEGORY_OPTIONS}
        ariaLabel={t("事件类别")}
        onChange={onCategoryChange}
      />
      {turnNav && turnNav.totalTurns > 0 ? (
        <div
          className={`conversation-turn-nav${turnNav.enabled ? "" : " is-disabled"}`}
          role="group"
          aria-label={t("按轮次导航")}
        >
          <Button
            variant="icon"
            size="sm"
            aria-label={t("上一轮")}
            title={turnNav.enabled ? t("上一轮") : t("仅在「全部」或「提问」视图可用")}
            disabled={!turnNav.enabled || !turnNav.canPrev}
            onClick={turnNav.onPrev}
          >
            <Icon name="chevron" size={12} className="conversation-turn-prev-icon" />
          </Button>
          <span
            className="conversation-turn-count"
            aria-live="polite"
            title={
              turnNav.enabled
                ? t("第 {v0} 轮（人类提问）", {
                    v0: formatTurnPosition(turnNav.activeTurnIndex, turnNav.totalTurns),
                  })
                : t("仅在「全部」或「提问」视图可用")
            }
          >
            {t("轮次 {v0}", {
              v0: formatTurnPosition(turnNav.activeTurnIndex, turnNav.totalTurns),
            })}
          </span>
          <Button
            variant="icon"
            size="sm"
            aria-label={t("下一轮")}
            title={turnNav.enabled ? t("下一轮") : t("仅在「全部」或「提问」视图可用")}
            disabled={!turnNav.enabled || !turnNav.canNext}
            onClick={turnNav.onNext}
          >
            <Icon name="chevron" size={12} className="conversation-turn-next-icon" />
          </Button>
        </div>
      ) : null}
      <div className="conversation-events-search">
        <Icon name="search" size={13} className="conversation-events-search-icon" />
        <input
          ref={inputRef}
          type="search"
          className="conversation-events-search-input"
          value={query}
          placeholder={t("搜索本场事件")}
          title={t("搜索本场事件 (⌘F / Ctrl+F)")}
          aria-label={t("搜索本场事件")}
          onChange={(event) => onQueryChange(event.target.value)}
          onKeyDown={handleKeyDown}
        />
        {hasQuery ? (
          <div className="conversation-events-search-nav">
            {error ? (
              <span className="conversation-events-search-error" role="alert" title={error}>
                {t("搜索失败")}</span>
            ) : (
              <span className="conversation-events-search-count" aria-live="polite">
                {searching ? "…" : formatSearchHitPosition(activeIndex, totalHits)}
              </span>
            )}
            <Button
              variant="icon"
              size="sm"
              aria-label={t("上一处")}
              title={t("上一处 (Shift+Enter)")}
              disabled={searching || totalHits === 0}
              onClick={onPrev}
            >
              <Icon name="chevron" size={12} className="conversation-search-prev-icon" />
            </Button>
            <Button
              variant="icon"
              size="sm"
              aria-label={t("下一处")}
              title={t("下一处 (Enter)")}
              disabled={searching || totalHits === 0}
              onClick={onNext}
            >
              <Icon name="chevron" size={12} className="conversation-search-next-icon" />
            </Button>
            <Button
              variant="icon"
              size="sm"
              aria-label={t("清空搜索")}
              title={t("清空搜索 (Esc)")}
              onClick={onClear}
            >
              <Icon name="close" size={12} />
            </Button>
          </div>
        ) : null}
      </div>
    </div>
  );
}
