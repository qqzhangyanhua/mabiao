import { useEffect, useRef, type KeyboardEvent, type RefObject } from "react";
import { useDismissible } from "../hooks/useDismissible";
import { primaryModifierLabel } from "../hooks/useKeyboardShortcuts";
import { Icon } from "../icons";
import {
  CONVERSATION_EVENT_CATEGORY_OPTIONS,
  formatSearchHitPosition,
} from "../lib/conversationEventSearch";
import type { ConversationToolsMode } from "../lib/conversationSplitPrefs";
import { formatTurnPosition } from "../lib/conversationTurnNav";
import { consumeEscape } from "../lib/escapeShortcut";
import { formatClock } from "../lib/format";
import type { ConversationEventCategory } from "../types";
import type { ConversationTurnNavProps } from "./type";
import { Button } from "./ui/Button";
import { Segmented } from "./ui/Segmented";
import { t } from "../i18n/index";

const TOOLS_MODE_CYCLE: readonly ConversationToolsMode[] = ["compact", "hidden", "expanded"];

function toolsModeCopy(mode: ConversationToolsMode): { label: string; hint: string } {
  if (mode === "hidden") {
    return { label: t("仅看对话"), hint: t("隐藏工具调用，仅保留对话正文") };
  }
  if (mode === "expanded") {
    return { label: t("步骤展开"), hint: t("自动展开全部工具调用") };
  }
  return { label: t("步骤折叠"), hint: t("工具过程默认折叠显示") };
}

function nextToolsMode(current: ConversationToolsMode): ConversationToolsMode {
  const index = TOOLS_MODE_CYCLE.indexOf(current);
  return TOOLS_MODE_CYCLE[(index + 1) % TOOLS_MODE_CYCLE.length] ?? "compact";
}

function shortClock(iso: string | null): string | null {
  if (!iso) {
    return null;
  }
  const full = formatClock(iso);
  return full.split(" ")[1] || full;
}

export function ConversationEventToolbar({
  category,
  onCategoryChange,
  toolsMode = "compact",
  onToolsModeChange,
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
  toolsMode?: ConversationToolsMode;
  onToolsModeChange?: (mode: ConversationToolsMode) => void;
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
  const {
    open: outlineOpen,
    setOpen: setOutlineOpen,
    rootRef: outlineRef,
  } = useDismissible(false);
  const activeOutlineRef = useRef<HTMLButtonElement | null>(null);
  const canOpenOutline = Boolean(
    turnNav &&
      turnNav.enabled &&
      turnNav.items &&
      turnNav.items.length > 1 &&
      turnNav.onJumpToTurn,
  );
  const showOutline = outlineOpen && canOpenOutline;
  const toolsCopy = toolsModeCopy(toolsMode);
  const findShortcut = `${primaryModifierLabel()}F`;

  useEffect(() => {
    if (!showOutline) {
      return;
    }
    activeOutlineRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [showOutline]);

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
      <div className="conversation-events-toolbar-left">
        <Segmented
          value={category}
          options={CONVERSATION_EVENT_CATEGORY_OPTIONS}
          ariaLabel={t("事件类别")}
          onChange={onCategoryChange}
        />
        {category === "all" && onToolsModeChange ? (
          <button
            type="button"
            className={
              toolsMode === "compact"
                ? "conversation-tools-mode-btn"
                : "conversation-tools-mode-btn is-active"
            }
            aria-label={`${t("工具步骤显示模式")}：${toolsCopy.label}`}
            title={toolsCopy.hint}
            onClick={() => onToolsModeChange(nextToolsMode(toolsMode))}
          >
            <Icon name={toolsMode === "hidden" ? "eyeOff" : "sliders"} size={12} />
            <span>{toolsCopy.label}</span>
          </button>
        ) : null}
      </div>

      <div className="conversation-events-toolbar-right">
        {turnNav && turnNav.totalTurns > 0 ? (
          <div className="conversation-turn-nav-wrap" ref={outlineRef}>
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
              {canOpenOutline ? (
                <button
                  type="button"
                  className={
                    showOutline
                      ? "conversation-turn-count-btn is-open"
                      : "conversation-turn-count-btn"
                  }
                  aria-haspopup="listbox"
                  aria-expanded={showOutline}
                  aria-label={t("打开轮次目录")}
                  title={t("对话大纲")}
                  onClick={() => setOutlineOpen((open) => !open)}
                >
                  <span className="conversation-turn-count" aria-live="polite">
                    {t("轮次 {v0}", {
                      v0: formatTurnPosition(turnNav.activeTurnIndex, turnNav.totalTurns),
                    })}
                  </span>
                  <Icon name="listTree" size={11} className="conversation-turn-outline-icon" />
                </button>
              ) : (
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
              )}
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

            {showOutline && turnNav.items ? (
              <div
                className="conversation-turn-outline"
                role="listbox"
                aria-label={t("轮次目录")}
              >
                <div className="conversation-turn-outline-head">
                  <strong>{t("对话大纲")}</strong>
                  <span className="muted">
                    {formatTurnPosition(turnNav.activeTurnIndex, turnNav.totalTurns)}
                  </span>
                </div>
                <div className="conversation-turn-outline-list">
                  {turnNav.items.map((item) => {
                    const active = item.index === turnNav.activeTurnIndex;
                    const clock = shortClock(item.occurredAt);
                    return (
                      <button
                        key={item.eventId}
                        ref={active ? activeOutlineRef : undefined}
                        type="button"
                        role="option"
                        aria-selected={active}
                        className={
                          active
                            ? "conversation-turn-outline-item is-active"
                            : "conversation-turn-outline-item"
                        }
                        onClick={() => {
                          setOutlineOpen(false);
                          turnNav.onJumpToTurn?.(item.index);
                        }}
                      >
                        <span className="conversation-turn-outline-num">#{item.index + 1}</span>
                        <span className="conversation-turn-outline-text">
                          {item.preview ??
                            (item.loaded ? t("第 {v0} 轮", { v0: item.index + 1 }) : t("未加载（点击跳转）"))}
                        </span>
                        {clock ? (
                          <time className="conversation-turn-outline-time">{clock}</time>
                        ) : null}
                      </button>
                    );
                  })}
                </div>
              </div>
            ) : null}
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
                  {t("搜索失败")}
                </span>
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
          ) : (
            <kbd className="conversation-events-search-kbd" aria-hidden="true">
              {findShortcut}
            </kbd>
          )}
        </div>
      </div>
    </div>
  );
}
