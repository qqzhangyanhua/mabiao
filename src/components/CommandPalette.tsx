import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { isMacPlatform, primaryModifierLabel } from "../hooks/useKeyboardShortcuts";
import { Icon } from "../icons";
import {
  buildCommandPaletteModel,
  CONVERSATION_SEARCH_DEBOUNCE_MS,
  RECENT_CONVERSATION_FETCH_SIZE,
  resolveDimensionQuickFilter,
  SEARCH_CONVERSATION_LIMIT,
  stepCommandIndex,
  type CommandPaletteItem,
} from "../lib/commandPalette";
import { consumeEscape } from "../lib/escapeShortcut";
import { hasDimensionFilters } from "../lib/filterChips";
import type { FilterPreset } from "../lib/filterPresets";
import type { ThemeMode } from "../hooks/useTheme";
import type { ConversationPage, ConversationSessionRow, Filter, FilterOptions, View } from "../types";
import { SourceIcon } from "./SourceIcon";
import { t } from "../i18n/index";

export type CommandPaletteProps = {
  open: boolean;
  view: View;
  filter: Filter;
  options: FilterOptions;
  filterPresets: readonly FilterPreset[];
  isMac?: boolean;
  onClose: () => void;
  onNavigate: (view: View) => void;
  onOpenSettingsAnchor: (anchor: string) => void;
  onRefresh: () => void;
  onClearFilters: () => void;
  onRestoreOnboarding: () => void;
  onApplyFilterPreset: (preset: FilterPreset) => void;
  onApplyDimensionFilter: (nextFilter: Filter, targetView: View) => void;
  onOpenConversation: (session: { id: string; source: string }) => void;
  onApplyRangePreset?: (preset: "today" | "7" | "30" | "month" | "all") => void;
  onSetThemeMode?: (mode: ThemeMode) => void;
  onRefreshOfficialQuota?: () => void;
  onOpenReportShare?: () => void;
};

type DialogProps = Omit<CommandPaletteProps, "open">;

function optionDomId(index: number): string {
  return `command-palette-option-${index}`;
}

function CommandPaletteDialog({
  view,
  filter,
  options,
  filterPresets,
  isMac,
  onClose,
  onNavigate,
  onOpenSettingsAnchor,
  onRefresh,
  onClearFilters,
  onRestoreOnboarding,
  onApplyFilterPreset,
  onApplyDimensionFilter,
  onOpenConversation,
  onApplyRangePreset = () => undefined,
  onSetThemeMode = () => undefined,
  onRefreshOfficialQuota = () => undefined,
  onOpenReportShare = () => undefined,
}: DialogProps) {
  const mac = isMac ?? isMacPlatform();
  const modLabel = primaryModifierLabel(mac);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const skipRestoreFocusRef = useRef(false);
  const searchGeneration = useRef(0);

  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [recentConversations, setRecentConversations] = useState<ConversationSessionRow[]>([]);
  const [loadingRecent, setLoadingRecent] = useState(true);
  const [searchConversations, setSearchConversations] = useState<ConversationSessionRow[]>([]);
  const [searchingConversations, setSearchingConversations] = useState(false);

  const trimmedQuery = query.trim();

  // Mount focus + capture-phase Escape isolation (never leaks to clear-filters or conversation detail)
  useEffect(() => {
    const previousFocus =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    inputRef.current?.focus();

    function onDocKeyDown(event: KeyboardEvent) {
      if (consumeEscape(event)) {
        onClose();
      }
    }
    document.addEventListener("keydown", onDocKeyDown, true);
    return () => {
      document.removeEventListener("keydown", onDocKeyDown, true);
      if (!skipRestoreFocusRef.current && previousFocus?.isConnected) {
        previousFocus.focus();
      }
    };
  }, [onClose]);

  // Fetch recent openable conversations once on open
  useEffect(() => {
    let cancelled = false;
    void invoke<ConversationPage>("get_conversation_sessions_page", {
      query: { search: null, page: 1, page_size: RECENT_CONVERSATION_FETCH_SIZE },
    })
      .then((page) => {
        if (!cancelled) {
          setRecentConversations(page.rows);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setRecentConversations([]);
        }
      })
      .finally(() => {
        if (!cancelled) {
          setLoadingRecent(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, []);

  // Debounced (150ms) conversation search with stale-request cancellation
  useEffect(() => {
    const generation = ++searchGeneration.current;
    if (!trimmedQuery) {
      return;
    }
    const timer = window.setTimeout(() => {
      void invoke<ConversationPage>("get_conversation_sessions_page", {
        query: { search: trimmedQuery, page: 1, page_size: SEARCH_CONVERSATION_LIMIT },
      })
        .then((page) => {
          if (generation === searchGeneration.current) {
            setSearchConversations(page.rows);
          }
        })
        .catch(() => {
          if (generation === searchGeneration.current) {
            setSearchConversations([]);
          }
        })
        .finally(() => {
          if (generation === searchGeneration.current) {
            setSearchingConversations(false);
          }
        });
    }, CONVERSATION_SEARCH_DEBOUNCE_MS);
    return () => {
      window.clearTimeout(timer);
    };
  }, [trimmedQuery]);

  const hasActiveFilters = useMemo(() => hasDimensionFilters(filter), [filter]);
  const conversations = trimmedQuery ? searchConversations : recentConversations;

  const { groups, flatItems, indexById } = useMemo(() => {
    const built = buildCommandPaletteModel({
      query,
      isMac: mac,
      options,
      filterPresets,
      hasActiveFilters,
      conversations,
    });
    const map = new Map<string, number>();
    built.flatItems.forEach((item, index) => {
      map.set(item.id, index);
    });
    return { ...built, indexById: map };
  }, [query, mac, options, filterPresets, hasActiveFilters, conversations]);

  const activeIndex =
    flatItems.length === 0 ? -1 : Math.min(Math.max(selectedIndex, 0), flatItems.length - 1);
  const activeItem = activeIndex >= 0 ? flatItems[activeIndex] : null;

  useEffect(() => {
    if (activeIndex < 0) {
      return;
    }
    const activeEl = listRef.current?.querySelector<HTMLElement>(
      `#${optionDomId(activeIndex)}`,
    );
    activeEl?.scrollIntoView?.({ block: "nearest" });
  }, [activeIndex]);

  function handleQueryChange(next: string) {
    const prevTrimmed = query.trim();
    const nextTrimmed = next.trim();
    setQuery(next);
    setSelectedIndex(0);
    if (!nextTrimmed) {
      setSearchConversations([]);
      setSearchingConversations(false);
    } else if (nextTrimmed !== prevTrimmed) {
      setSearchConversations([]);
      setSearchingConversations(true);
    }
  }

  function executeItem(item: CommandPaletteItem) {
    skipRestoreFocusRef.current = true;
    onClose();
    const { action } = item;
    switch (action.kind) {
      case "view":
        onNavigate(action.view);
        return;
      case "settings-anchor":
        onOpenSettingsAnchor(action.anchor);
        return;
      case "refresh":
        onRefresh();
        return;
      case "clear-filters":
        onClearFilters();
        return;
      case "restore-onboarding":
        onRestoreOnboarding();
        return;
      case "filter-preset":
        onApplyFilterPreset(action.preset);
        return;
      case "filter-project":
      case "filter-source":
      case "filter-model":
      case "filter-provider": {
        const resolved = resolveDimensionQuickFilter(view, filter, action);
        onApplyDimensionFilter(resolved.nextFilter, resolved.targetView);
        return;
      }
      case "range-preset":
        onApplyRangePreset(action.preset);
        return;
      case "theme-mode":
        onSetThemeMode(action.mode);
        return;
      case "refresh-official-quota":
        onRefreshOfficialQuota();
        return;
      case "open-report-share":
        onOpenReportShare();
        return;
      case "conversation":
        onOpenConversation({ id: action.session_id, source: action.source });
        return;
    }
  }

  function handleDialogKeyDown(event: ReactKeyboardEvent<HTMLDivElement>) {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setSelectedIndex(stepCommandIndex(activeIndex, flatItems.length, 1));
      return;
    }
    if (event.key === "ArrowUp") {
      event.preventDefault();
      setSelectedIndex(stepCommandIndex(activeIndex, flatItems.length, -1));
      return;
    }
    if (event.key === "Enter" && !event.nativeEvent.isComposing && activeItem) {
      event.preventDefault();
      executeItem(activeItem);
    }
  }

  const loadingHint = trimmedQuery
    ? searchingConversations
      ? t("正在检索对话记录…")
      : null
    : loadingRecent
      ? t("正在加载最近对话…")
      : null;

  return (
    <div
      className="command-palette-backdrop"
      data-testid="command-palette-backdrop"
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      <div
        className="command-palette"
        role="dialog"
        aria-modal="true"
        aria-label={t("命令面板")}
        onKeyDown={handleDialogKeyDown}
      >
        <div className="command-palette-search">
          <span className="command-palette-search-icon" aria-hidden="true">
            <Icon name="search" size={16} />
          </span>
          <input
            ref={inputRef}
            type="text"
            className="command-palette-input"
            role="combobox"
            aria-expanded="true"
            aria-autocomplete="list"
            aria-controls="command-palette-listbox"
            aria-activedescendant={activeIndex >= 0 ? optionDomId(activeIndex) : undefined}
            aria-label={t("搜索命令、视图、设置项、维度或对话记录")}
            placeholder={t("搜索视图、设置项、筛选预设、项目、来源、模型、接口或对话…")}
            value={query}
            onChange={(event) => handleQueryChange(event.target.value)}
          />
          {query ? (
            <button
              type="button"
              className="command-palette-clear"
              aria-label={t("清空搜索词")}
              onClick={() => {
                handleQueryChange("");
                inputRef.current?.focus();
              }}
            >
              <Icon name="close" size={14} />
            </button>
          ) : null}
          <kbd className="command-palette-kbd">Esc</kbd>
        </div>

        <div
          ref={listRef}
          id="command-palette-listbox"
          className="command-palette-list"
          role="listbox"
          aria-label={t("命令结果")}
        >
          {groups.length > 0 ? (
            groups.map((group) => {
              const headingId = `command-palette-group-${group.id}`;
              return (
                <div
                  key={group.id}
                  className="command-palette-group"
                  role="group"
                  aria-labelledby={headingId}
                >
                  <div id={headingId} className="command-palette-group-label">
                    {t(group.label)}
                  </div>
                  {group.items.map((item) => {
                    const itemIndex = indexById.get(item.id) ?? -1;
                    const isSelected = itemIndex === activeIndex;
                    return (
                      <button
                        key={item.id}
                        id={optionDomId(itemIndex)}
                        type="button"
                        role="option"
                        aria-selected={isSelected}
                        className={
                          isSelected ? "command-palette-item is-active" : "command-palette-item"
                        }
                        onMouseEnter={() => {
                          if (itemIndex >= 0) {
                            setSelectedIndex(itemIndex);
                          }
                        }}
                        onClick={() => executeItem(item)}
                      >
                        <span className="command-palette-item-icon" aria-hidden="true">
                          {item.sourceSlug ? (
                            <SourceIcon source={item.sourceSlug} size={16} />
                          ) : (
                            <Icon name={item.icon ?? "overview"} size={15} />
                          )}
                        </span>
                        <span className="command-palette-item-body">
                          <span className="command-palette-item-label">{t(item.label)}</span>
                          <span className="command-palette-item-sub">{t(item.subtitle)}</span>
                          {item.snippet ? (
                            <span className="command-palette-item-snippet">{item.snippet}</span>
                          ) : null}
                        </span>
                        <span className="command-palette-item-meta">
                          {item.badge ? (
                            <span className="command-palette-badge">{item.badge}</span>
                          ) : null}
                          {item.shortcut ? (
                            <kbd className="command-palette-kbd">{item.shortcut}</kbd>
                          ) : null}
                        </span>
                      </button>
                    );
                  })}
                </div>
              );
            })
          ) : (
            <div className="command-palette-empty" role="status">
              {searchingConversations
                ? t("正在检索对话记录…")
                : t("没有匹配的视图、设置项、筛选预设、维度或对话记录")}
            </div>
          )}
        </div>

        <footer className="command-palette-foot">
          <div className="command-palette-hints">
            <span>
              <kbd className="command-palette-kbd">↑↓</kbd> {t("选择")}</span>
            <span>
              <kbd className="command-palette-kbd">Enter</kbd> {t("执行")}</span>
            <span>
              <kbd className="command-palette-kbd">Esc</kbd> {t("关闭")}</span>
            <span>
              <kbd className="command-palette-kbd">{modLabel}K</kbd> {t("切换")}</span>
          </div>
          {loadingHint ? <span className="command-palette-status">{loadingHint}</span> : null}
        </footer>
      </div>
    </div>
  );
}

export function CommandPalette({ open, ...dialogProps }: CommandPaletteProps) {
  if (!open) {
    return null;
  }
  return <CommandPaletteDialog {...dialogProps} />;
}
