import { invoke } from "@tauri-apps/api/core";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { isTypingTarget } from "../hooks/useKeyboardShortcuts";
import {
  conversationFocusToRestore,
  hashForConversation,
  replaceLocationHash,
} from "../lib/viewHash";
import { conversationKey } from "../lib/conversationCache";
import { conversationSourcesFromUsageFilter } from "../lib/conversationDisplay";
import {
  clampSplitWidth,
  DEFAULT_SPLIT_WIDTH,
  loadMasterCollapsed,
  loadSplitWidth,
  MAX_SPLIT_WIDTH,
  MIN_SPLIT_WIDTH,
  saveMasterCollapsed,
  saveSplitWidth,
  SPLIT_RESIZE_STEP,
} from "../lib/conversationSplitPrefs";
import {
  currentConversationFrame,
  initialConversationNavigationState,
  transitionConversationNavigation,
} from "../lib/conversationNavigation";
import { consumeEscape, consumeRefreshShortcut } from "../lib/escapeShortcut";
import { useConversationCatalog } from "../lib/useConversationCatalog";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import { useConversationDetailLoader } from "../lib/useConversationDetailLoader";
import { useConversationTimelineFollow } from "../lib/useConversationTimelineFollow";
import { useClaudeRelocate } from "../lib/useClaudeRelocate";
import { useSessionTrash } from "../lib/useSessionTrash";
import type {
  ConversationAgentLink,
  ConversationDetailDto,
  ConversationFocus,
  ConversationQuery,
  ConversationSessionRow,
  Filter,
  SessionCheckupFinding,
  WorkNotesSessionSummary,
} from "../types";
import { ConversationCatalog } from "./ConversationCatalog";
import { ConversationDetailView } from "./ConversationDetailView";
import { ConversationDialogs } from "./ConversationDialogs";
import { ConversationSplitList } from "./ConversationSplitList";
import { EmptyState } from "./EmptyState";
import { SessionCheckupPanel } from "./SessionCheckupPanel";
import { SessionTrashPanel } from "./SessionTrashPanel";
import { Button } from "./ui/Button";
import { Segmented } from "./ui/Segmented";
import { t } from "../i18n/index";
import type { ConversationSessionNavProps } from "./type";

type ConversationLayoutMode = "split" | "table";
const CONVERSATION_LAYOUT_KEY = "mabiao:conversation-layout";

function loadConversationLayout(): ConversationLayoutMode {
  try {
    const saved = window.localStorage.getItem(CONVERSATION_LAYOUT_KEY);
    if (saved === "split" || saved === "table") {
      return saved;
    }
  } catch {
    // ignore storage errors
  }
  return typeof window !== "undefined" && window.innerWidth >= 1120 ? "split" : "table";
}

const LAYOUT_OPTIONS = [
  { value: "split", label: "分栏阅读" },
  { value: "table", label: "表格视图" },
] as const;

export function Conversations({
  filter,
  revision,
  focus,
  onFocusConsumed,
  onOpenRemoteServerSettings,
  onSessionsMutated,
  onError,
}: {
  filter: Filter;
  revision: number;
  focus?: ConversationFocus | null;
  onFocusConsumed?: () => void;
  onOpenRemoteServerSettings?: () => void;
  onSessionsMutated?: () => void;
  onError?: (error: unknown) => void;
}) {
  const tokenBasis = useTokenDisplayBasis();
  const {
    searchInput,
    setSearchInput,
    search,
    setSearch,
    toolNames,
    setToolNames,
    toolFailed,
    setToolFailed,
    toolNameOptions,
    sortBy,
    sortDir,
    sortExplicit,
    viewMode,
    setViewMode,
    pageSize,
    setSort,
    loadExportRows,
    page,
    setPage,
    pageData,
    loading: catalogLoading,
    error: catalogError,
    indexProgress,
    indexProgressVisible,
    indexEtaSeconds,
    reload: reloadCatalog,
  } = useConversationCatalog({ filter, revision, onError, tokenBasis });
  const [navigation, setNavigation] = useState(initialConversationNavigationState);
  const [recordsView, setRecordsView] = useState<"catalog" | "checkup" | "trash">("catalog");
  const [layoutMode, setLayoutModeState] = useState<ConversationLayoutMode>(loadConversationLayout);
  const [splitWidth, setSplitWidth] = useState<number>(loadSplitWidth);
  const [resizingSplit, setResizingSplit] = useState(false);
  const [masterCollapsed, setMasterCollapsedState] = useState<boolean>(loadMasterCollapsed);
  const [focusMode, setFocusMode] = useState(false);
  const splitSearchRef = useRef<HTMLInputElement | null>(null);
  const splitShellRef = useRef<HTMLDivElement | null>(null);
  const splitDragRef = useRef<{
    pointerId: number;
    startX: number;
    startWidth: number;
    containerWidth: number;
  } | null>(null);
  const splitWidthRef = useRef(splitWidth);
  useEffect(() => {
    splitWidthRef.current = splitWidth;
  }, [splitWidth]);

  function setLayoutMode(next: ConversationLayoutMode) {
    setLayoutModeState(next);
    if (next === "table") {
      setFocusMode(false);
    }
    try {
      window.localStorage.setItem(CONVERSATION_LAYOUT_KEY, next);
    } catch {
      // ignore storage errors
    }
  }

  const setMasterCollapsed = useCallback((next: boolean) => {
    setMasterCollapsedState(next);
    saveMasterCollapsed(next);
  }, []);

  const toggleMasterCollapsed = useCallback(() => {
    if (focusMode) {
      setFocusMode(false);
      setMasterCollapsed(false);
      return;
    }
    setMasterCollapsedState((current) => {
      const next = !current;
      saveMasterCollapsed(next);
      return next;
    });
  }, [focusMode, setMasterCollapsed]);

  const toggleFocusMode = useCallback(() => {
    setFocusMode((current) => !current);
  }, []);

  function handleSplitPointerDown(event: ReactPointerEvent<HTMLDivElement>) {
    if (event.button !== 0) {
      return;
    }
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    const containerWidth = splitShellRef.current?.getBoundingClientRect().width ?? 0;
    splitDragRef.current = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startWidth: splitWidthRef.current,
      containerWidth,
    };
    setResizingSplit(true);
  }

  function handleSplitPointerMove(event: ReactPointerEvent<HTMLDivElement>) {
    const drag = splitDragRef.current;
    if (!drag || drag.pointerId !== event.pointerId) {
      return;
    }
    const next = clampSplitWidth(drag.startWidth + (event.clientX - drag.startX), drag.containerWidth);
    setSplitWidth(next);
  }

  function finishSplitDrag(event: ReactPointerEvent<HTMLDivElement>) {
    const drag = splitDragRef.current;
    if (!drag || drag.pointerId !== event.pointerId) {
      return;
    }
    splitDragRef.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    setResizingSplit(false);
    saveSplitWidth(splitWidthRef.current);
  }

  function resetSplitWidth() {
    const containerWidth = splitShellRef.current?.getBoundingClientRect().width ?? 0;
    const next = clampSplitWidth(DEFAULT_SPLIT_WIDTH, containerWidth);
    setSplitWidth(next);
    saveSplitWidth(next);
  }

  function handleSplitKeyDown(event: ReactKeyboardEvent<HTMLDivElement>) {
    const containerWidth = splitShellRef.current?.getBoundingClientRect().width ?? 0;
    if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
      event.preventDefault();
      const delta = event.key === "ArrowRight" ? SPLIT_RESIZE_STEP : -SPLIT_RESIZE_STEP;
      const next = clampSplitWidth(splitWidthRef.current + delta, containerWidth);
      setSplitWidth(next);
      saveSplitWidth(next);
    } else if (event.key === "Home" || event.key === "Enter") {
      event.preventDefault();
      resetSplitWidth();
    }
  }
  const catalogQuery = useMemo<ConversationQuery>(
    () => ({
      search: search || null,
      sources: filter.sources,
      projects: filter.projects,
      models: filter.models,
      providers: filter.providers,
      from: filter.from,
      to: filter.to,
      tool_names: toolNames,
      tool_failed: toolFailed,
    }),
    [filter, search, toolNames, toolFailed],
  );
  const handleSessionsMutated = useCallback(() => {
    reloadCatalog();
    onSessionsMutated?.();
  }, [reloadCatalog, onSessionsMutated]);
  const trash = useSessionTrash({
    revision,
    rows: pageData.rows,
    catalogQuery,
    onMutated: handleSessionsMutated,
    onError,
  });
  const relocate = useClaudeRelocate({ onMutated: handleSessionsMutated });
  const [checkupContextKey, setCheckupContextKey] = useState<string | null>(null);
  const [matchFocus, setMatchFocus] = useState<{
    eventId: string;
    sequence: number;
    snippet: string | null;
    query: string;
  } | null>(null);
  const currentFrame = currentConversationFrame(navigation);
  const selected = currentFrame?.session ?? null;
  const selectedKey = selected ? conversationKey(selected) : null;
  const detailTab = currentFrame?.tab ?? "events";
  const follow = useConversationTimelineFollow();
  const loader = useConversationDetailLoader({
    selected,
    selectedKey,
    onError,
    follow,
  });
  const { fetchDetail, clearExport, reset: resetDetail, exportConversation } = loader;
  const [summaryTarget, setSummaryTarget] = useState<ConversationSessionRow | null>(null);
  const [viewTarget, setViewTarget] = useState<ConversationSessionRow | null>(null);
  const [pushOpen, setPushOpen] = useState(false);
  const { prepareOpen, prepareClose, prepareBack, prepareEnterChild, rememberEventsScroll } =
    follow;
  const usageIdentity =
    selected && loader.detail
      ? `${selected.source}:${selected.session_id}:${loader.detail.revision}:${revision}`
      : "";

  useEffect(() => {
    if (!navigation.focus_relationship_id) return;
    const relationshipId = navigation.focus_relationship_id;
    const frame = window.requestAnimationFrame(() => {
      const target = [...document.querySelectorAll<HTMLElement>("[data-relationship-id]")].find(
        (element) => element.dataset.relationshipId === relationshipId,
      );
      target?.focus();
      setNavigation((current) =>
        transitionConversationNavigation(current, { type: "focus_restored" }),
      );
    });
    return () => window.cancelAnimationFrame(frame);
  }, [navigation.focus_relationship_id]);

  const selectedSource = selected?.source ?? null;
  const selectedSessionId = selected?.session_id ?? null;

  useEffect(() => {
    if (!selectedSource || !selectedSessionId) {
      return;
    }
    replaceLocationHash(hashForConversation(selectedSource, selectedSessionId));
  }, [selectedSource, selectedSessionId]);

  const loadDetail = useCallback(
    (
      session: ConversationSessionRow,
      locate?: {
        eventId?: string | null;
        sequence?: number | null;
        contextKey?: string | null;
      },
    ) => {
      const eventId = locate ? (locate.eventId ?? null) : session.match_event_id;
      const sequence = locate ? (locate.sequence ?? null) : session.match_sequence;
      const bodyHit =
        !locate && session.match_field === "body" && Boolean(eventId) && sequence != null;
      const checkupHit = Boolean(locate && eventId && sequence != null);
      setMatchFocus(
        checkupHit && eventId && sequence != null
          ? { eventId, sequence, snippet: null, query: "" }
          : bodyHit && eventId && sequence != null
            ? {
                eventId,
                sequence,
                snippet: session.match_snippet ?? null,
                query: search,
              }
            : null,
      );
      setCheckupContextKey(locate?.contextKey ?? null);
      setNavigation((current) =>
        transitionConversationNavigation(current, { type: "open_root", session }),
      );
      clearExport();
      prepareOpen(bodyHit || checkupHit);
      fetchDetail(session);
    },
    [search, clearExport, fetchDetail, prepareOpen],
  );

  useEffect(() => {
    const restore = conversationFocusToRestore(focus ?? null, window.location.hash);
    if (!restore) {
      return;
    }
    const source = restore.source;
    const sessionId = restore.session_id;
    if (focus) {
      onFocusConsumed?.();
    }
    invoke<ConversationDetailDto>("get_conversation_detail", {
      source,
      sessionId,
    })
      .then((detail) => {
        // 纯前缀副本不单列：从外部链接进来时直接落到它并入的那场会话，与目录、搜索一致。
        loadDetail(detail.agent_relations.folded_into ?? detail.session);
      })
      .catch((error) => {
        setSearchInput(sessionId);
        setSearch(sessionId);
        onError?.(error);
      });
  }, [focus, loadDetail, onError, onFocusConsumed, setSearch, setSearchInput]);

  function closeDetail() {
    replaceLocationHash("conversations");
    setFocusMode(false);
    setNavigation((current) => transitionConversationNavigation(current, { type: "close" }));
    resetDetail();
    prepareClose();
    setMatchFocus(null);
  }

  function backToParent() {
    const scrollTop = navigation.frames.at(-2)?.scroll_top ?? 0;
    setNavigation((current) => transitionConversationNavigation(current, { type: "back" }));
    prepareBack(scrollTop);
  }

  const inSplitCatalog = recordsView === "catalog" && layoutMode === "split" && !trash.selectionMode;
  const effectiveFocusMode = Boolean(selected) && focusMode && recordsView === "catalog";
  const effectiveMasterCollapsed = masterCollapsed || effectiveFocusMode;

  useEffect(() => {
    if (
      !inSplitCatalog ||
      selected ||
      catalogLoading ||
      pageData.rows.length === 0 ||
      conversationFocusToRestore(focus ?? null, window.location.hash)
    ) {
      return;
    }
    const first = pageData.rows[0];
    if (!first) {
      return;
    }
    let cancelled = false;
    queueMicrotask(() => {
      if (!cancelled) {
        loadDetail(first);
      }
    });
    return () => {
      cancelled = true;
    };
  }, [catalogLoading, focus, inSplitCatalog, loadDetail, pageData.rows, selected]);

  const onDetailEscapeRef = useRef<() => void>(closeDetail);
  useEffect(() => {
    onDetailEscapeRef.current = () => {
      if (effectiveFocusMode) {
        setFocusMode(false);
        return;
      }
      if (navigation.frames.length > 1) {
        backToParent();
        return;
      }
      if (!inSplitCatalog) {
        closeDetail();
      }
    };
  });

  useEffect(() => {
    if (!selectedKey) {
      return;
    }
    function onKeyDown(event: KeyboardEvent) {
      if (event.metaKey || event.ctrlKey || event.altKey || event.defaultPrevented) {
        return;
      }
      if (!isTypingTarget(event.target) && consumeRefreshShortcut(event)) {
        return;
      }
      if (!effectiveFocusMode && navigation.frames.length <= 1 && inSplitCatalog) {
        return;
      }
      if (!consumeEscape(event)) {
        return;
      }
      onDetailEscapeRef.current();
    }
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [effectiveFocusMode, inSplitCatalog, navigation.frames.length, selectedKey]);

  function setDetailTab(tab: typeof detailTab) {
    setNavigation((current) => transitionConversationNavigation(current, { type: "set_tab", tab }));
  }

  function toggleChild(link: ConversationAgentLink) {
    setNavigation((current) =>
      transitionConversationNavigation(current, {
        type: "toggle_child",
        relationship_id: link.relationship_id,
      }),
    );
  }

  function applySummaries(session: ConversationSessionRow, summaries: WorkNotesSessionSummary[]) {
    reloadCatalog();
    setNavigation((current) => ({
      ...current,
      frames: current.frames.map((frame) =>
        frame.session.source === session.source && frame.session.session_id === session.session_id
          ? { ...frame, session: { ...frame.session, work_notes_summaries: summaries } }
          : frame,
      ),
    }));
    if (
      selected &&
      selected.source === session.source &&
      selected.session_id === session.session_id
    ) {
      fetchDetail({ ...selected, work_notes_summaries: summaries });
    }
  }

  function openChild(link: ConversationAgentLink) {
    if (!link.session) return;
    const parentScrollTop = follow.parentScrollTop();
    setNavigation((current) =>
      transitionConversationNavigation(current, {
        type: "enter_child",
        session: link.session!,
        relationship_id: link.relationship_id,
        parent_scroll_top: parentScrollTop,
      }),
    );
    prepareEnterChild();
    setMatchFocus(null);
    fetchDetail(link.session);
  }

  function openSummarize(session: ConversationSessionRow) {
    setViewTarget(null);
    setSummaryTarget(session);
  }

  function openViewSummary(session: ConversationSessionRow) {
    setSummaryTarget(null);
    setViewTarget(session);
  }

  useEffect(() => {
    if (recordsView !== "catalog") {
      return;
    }
    const rows = pageData.rows;
    function onListKeyDown(event: KeyboardEvent) {
      if (event.metaKey || event.ctrlKey || event.altKey || event.defaultPrevented) {
        return;
      }
      if (isTypingTarget(event.target)) {
        return;
      }
      if (document.querySelector('[role="dialog"][aria-modal="true"]')) {
        return;
      }
      if (event.key === "/" && inSplitCatalog) {
        event.preventDefault();
        if (effectiveFocusMode) {
          setFocusMode(false);
        }
        if (masterCollapsed) {
          setMasterCollapsed(false);
        }
        window.requestAnimationFrame(() => {
          splitSearchRef.current?.focus();
          splitSearchRef.current?.select();
        });
        return;
      }
      if (event.key === "[" && inSplitCatalog) {
        event.preventDefault();
        toggleMasterCollapsed();
        return;
      }
      if ((event.key === "z" || event.key === "Z") && selectedKey) {
        event.preventDefault();
        toggleFocusMode();
        return;
      }
      if ((event.key === "j" || event.key === "k") && rows.length > 0 && (inSplitCatalog || selectedKey)) {
        event.preventDefault();
        const currentIndex = selectedKey
          ? rows.findIndex((row) => conversationKey(row) === selectedKey)
          : -1;
        const delta = event.key === "j" ? 1 : -1;
        const nextIndex =
          currentIndex < 0
            ? delta > 0
              ? 0
              : rows.length - 1
            : Math.min(rows.length - 1, Math.max(0, currentIndex + delta));
        const target = rows[nextIndex];
        if (target && conversationKey(target) !== selectedKey) {
          loadDetail(target);
        }
      }
    }
    document.addEventListener("keydown", onListKeyDown);
    return () => document.removeEventListener("keydown", onListKeyDown);
  }, [
    effectiveFocusMode,
    inSplitCatalog,
    loadDetail,
    masterCollapsed,
    pageData.rows,
    recordsView,
    selectedKey,
    setMasterCollapsed,
    toggleFocusMode,
    toggleMasterCollapsed,
  ]);

  const linkedParent = loader.detail?.agent_relations.parent;
  const directParent = linkedParent?.status === "linked" ? linkedParent.session : null;
  const activeSessionIndex = selectedKey
    ? pageData.rows.findIndex((row) => conversationKey(row) === selectedKey)
    : -1;
  const sessionNav: ConversationSessionNavProps | null =
    activeSessionIndex >= 0 && pageData.rows.length > 1
      ? {
          index: activeSessionIndex,
          total: pageData.rows.length,
          canPrev: activeSessionIndex > 0,
          canNext: activeSessionIndex < pageData.rows.length - 1,
          onPrev: () => {
            const target = pageData.rows[activeSessionIndex - 1];
            if (target) loadDetail(target);
          },
          onNext: () => {
            const target = pageData.rows[activeSessionIndex + 1];
            if (target) loadDetail(target);
          },
        }
      : null;

  const detailPanel = selected ? (
    <ConversationDetailView
      session={loader.detail?.session ?? selected}
      detail={loader.detail}
      detailTab={detailTab}
      detailLoading={loader.detailLoading}
      detailError={loader.detailError}
      detailFileAvailable={loader.detailFileAvailable}
      pollError={loader.pollError}
      breadcrumb={
        navigation.frames.length > 1
          ? navigation.frames.map((frame) => frame.session.title).join(" / ")
          : null
      }
      parentAvailable={navigation.frames.length > 1 || Boolean(directParent)}
      expandedRelationshipIds={currentFrame?.expanded_relationship_ids ?? []}
      matchFocus={matchFocus}
      contextFocusKey={checkupContextKey}
      usageIdentity={usageIdentity}
      exportFormat={loader.exportFormat}
      exportStatus={loader.exportStatus}
      exportError={loader.exportError}
      follow={follow}
      splitMode={inSplitCatalog}
      masterCollapsed={effectiveMasterCollapsed}
      onToggleMasterCollapsed={inSplitCatalog ? toggleMasterCollapsed : undefined}
      focusMode={effectiveFocusMode}
      onToggleFocusMode={toggleFocusMode}
      sessionNav={sessionNav}
      onBack={navigation.frames.length > 1 ? backToParent : () => {
        if (directParent) loadDetail(directParent);
        else closeDetail();
      }}
      onExport={(format) => void exportConversation(format)}
      onSummarize={() => openSummarize(loader.detail?.session ?? selected)}
      onViewSummary={() => openViewSummary(loader.detail?.session ?? selected)}
      onTabChange={(tab) => {
        rememberEventsScroll(detailTab, tab);
        setDetailTab(tab);
      }}
      onRetry={() => fetchDetail(selected)}
      onToggleChild={toggleChild}
      onOpenChild={openChild}
      onOpenSession={(session) => loadDetail(session)}
      onError={onError}
    />
  ) : null;

  const splitShellStyle = {
    "--split-master-w": `${splitWidth}px`,
  } as CSSProperties;

  const view = selected && !inSplitCatalog ? (
    <div className={effectiveFocusMode ? "conversation-standalone-shell is-focus-mode" : "conversation-standalone-shell"}>
      {detailPanel}
    </div>
  ) : (
    <div className={effectiveFocusMode ? "conversation-records is-focus-mode" : "conversation-records"}>
      <div className="conversation-records-bar">
        <div className="conversation-records-switch">
          <Segmented
            ariaLabel={t("对话记录视图")}
            value={recordsView === "trash" ? "catalog" : recordsView}
            options={[
              { value: "catalog", label: t("目录") },
              { value: "checkup", label: t("会话体检") },
            ]}
            onChange={(next) => {
              setFocusMode(false);
              setRecordsView(next);
            }}
          />
        </div>
        {recordsView === "catalog" ? (
          <div className="conversation-layout-actions">
            <Segmented
              ariaLabel={t("会话展示布局")}
              value={layoutMode}
              options={LAYOUT_OPTIONS}
              onChange={(next) => {
                setLayoutMode(next);
                if (next === "split" && !selected && pageData.rows[0]) {
                  loadDetail(pageData.rows[0]);
                }
              }}
            />
          </div>
        ) : null}
      </div>
      {recordsView === "trash" ? (
        <SessionTrashPanel
          entries={trash.entries}
          trashRoot={trash.trashRoot}
          loading={trash.trashLoading}
          error={trash.trashError}
          restoringKey={trash.restoringKey}
          restoreNotice={trash.restoreNotice}
          restoreError={trash.restoreError}
          onRestore={(entry) => void trash.restoreEntry(entry)}
          onOpenTrashDir={() => void trash.openTrashDir()}
          onBack={() => setRecordsView("catalog")}
        />
      ) : inSplitCatalog ? (
        <div
          ref={splitShellRef}
          style={splitShellStyle}
          className={[
            "conversation-split-shell",
            effectiveMasterCollapsed ? "is-master-collapsed" : "",
            resizingSplit ? "is-resizing" : "",
          ]
            .filter(Boolean)
            .join(" ")}
        >
          {!effectiveMasterCollapsed ? (
            <>
              <ConversationSplitList
                searchInput={searchInput}
                onSearchInput={setSearchInput}
                search={search}
                searchInputRef={splitSearchRef}
                toolFailed={toolFailed}
                onToolFailed={setToolFailed}
                sortBy={sortBy}
                sortDir={sortDir}
                sortExplicit={sortExplicit}
                onSort={setSort}
                indexProgress={indexProgress}
                indexProgressVisible={indexProgressVisible}
                indexEtaSeconds={indexEtaSeconds}
                page={page}
                pageSize={pageSize}
                pageData={pageData}
                loading={catalogLoading}
                error={catalogError}
                selectedKey={selectedKey}
                onPage={setPage}
                onSelect={loadDetail}
                onPush={() => setPushOpen(true)}
              />
              <div
                className="conversation-split-resizer"
                role="separator"
                aria-orientation="vertical"
                aria-label={t("调整分栏宽度（双击重置）")}
                aria-valuemin={MIN_SPLIT_WIDTH}
                aria-valuemax={MAX_SPLIT_WIDTH}
                aria-valuenow={splitWidth}
                title={t("调整分栏宽度（双击重置）")}
                tabIndex={0}
                onPointerDown={handleSplitPointerDown}
                onPointerMove={handleSplitPointerMove}
                onPointerUp={finishSplitDrag}
                onPointerCancel={finishSplitDrag}
                onDoubleClick={resetSplitWidth}
                onKeyDown={handleSplitKeyDown}
              />
            </>
          ) : null}
          <div className="conversation-split-detail">
            {detailPanel ?? (
              <div className="conversation-split-empty">
                <EmptyState
                  icon="chat"
                  title={t("在左侧选择一条会话以查看完整对话与上下文")}
                  hint={t("支持 J / K 切换会话，/ 聚焦搜索，[ 收起列表，Z 专注阅读")}
                />
                {effectiveMasterCollapsed ? (
                  <Button size="sm" onClick={toggleMasterCollapsed}>
                    {t("展开会话列表")}
                  </Button>
                ) : null}
              </div>
            )}
          </div>
        </div>
      ) : recordsView === "catalog" ? (
        <ConversationCatalog
          searchInput={searchInput}
          onSearchInput={setSearchInput}
          search={search}
          page={page}
          onPage={setPage}
          pageData={pageData}
          loading={catalogLoading}
          error={catalogError}
          indexProgress={indexProgress}
          indexProgressVisible={indexProgressVisible}
          indexEtaSeconds={indexEtaSeconds}
          toolNames={toolNames}
          toolNameOptions={toolNameOptions}
          toolFailed={toolFailed}
          sortBy={sortBy}
          sortDir={sortDir}
          sortExplicit={sortExplicit}
          viewMode={viewMode}
          onViewModeChange={setViewMode}
          pageSize={pageSize}
          onSort={setSort}
          loadExportRows={loadExportRows}
          onToolNames={setToolNames}
          onToolFailed={setToolFailed}
          onPush={() => setPushOpen(true)}
          onOpen={loadDetail}
          onSummarize={openSummarize}
          onViewSummary={openViewSummary}
          sources={conversationSourcesFromUsageFilter(filter.sources)}
          relocateNotice={relocate.notice}
          onRelocateCandidates={relocate.open}
          trash={{
            trashCount: trash.trashCount,
            selectionMode: trash.selectionMode,
            selectedMap: trash.selectedMap,
            disabledSourceReasons: trash.disabledSourceReasons,
            inspectedByKey: trash.inspectedByKey,
            quickSelectBusy: trash.quickSelectBusy,
            quickSelectNotice: trash.quickSelectNotice,
            catalogNotice: trash.catalogNotice,
            onToggleSelectionMode: trash.toggleSelectionMode,
            onToggleSelectRow: trash.toggleRow,
            onToggleSelectPage: trash.togglePage,
            onClearSelection: trash.clearSelection,
            onQuickSelectLowToken: (maxTokens, label) =>
              void trash.quickSelectLowToken(maxTokens, label),
            onPreviewMoveToTrash: trash.openPreview,
            onOpenTrash: () => {
              void trash.reloadTrashList();
              setRecordsView("trash");
            },
          }}
        />
      ) : (
        <SessionCheckupPanel
          filter={filter}
          search={search}
          toolNames={toolNames}
          toolFailed={toolFailed}
          onOpen={openCheckup}
        />
      )}
    </div>
  );

  function openCheckup(finding: SessionCheckupFinding) {
    invoke<ConversationDetailDto>("get_conversation_detail", {
      source: finding.source,
      sessionId: finding.session_id,
    })
      .then((detail) => {
        loadDetail(detail.session, {
          eventId: finding.event_id,
          sequence: finding.event_sequence,
          contextKey: finding.context_item_key,
        });
      })
      .catch((error) => onError?.(error));
  }

  return (
    <>
      {view}
      <ConversationDialogs
        filter={filter}
        pushOpen={pushOpen}
        onClosePush={() => setPushOpen(false)}
        onOpenRemoteServerSettings={onOpenRemoteServerSettings}
        summaryTarget={summaryTarget}
        onCloseSummary={() => setSummaryTarget(null)}
        onGeneratedSummary={(session, summaries) => {
          applySummaries(session, summaries);
          setSummaryTarget(null);
          setViewTarget({ ...session, work_notes_summaries: summaries });
        }}
        viewTarget={viewTarget}
        onCloseViewSummary={() => setViewTarget(null)}
        trash={trash}
        relocate={relocate}
      />
    </>
  );
}
