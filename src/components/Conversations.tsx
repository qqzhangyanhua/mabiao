import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { isTypingTarget } from "../hooks/useKeyboardShortcuts";
import {
  conversationFocusToRestore,
  hashForConversation,
  replaceLocationHash,
} from "../lib/viewHash";
import { conversationKey } from "../lib/conversationCache";
import { conversationSourcesFromUsageFilter } from "../lib/conversationDisplay";
import {
  currentConversationFrame,
  initialConversationNavigationState,
  transitionConversationNavigation,
} from "../lib/conversationNavigation";
import { consumeEscape, consumeRefreshShortcut } from "../lib/escapeShortcut";
import { useConversationCatalog } from "../lib/useConversationCatalog";
import { useConversationDetailLoader } from "../lib/useConversationDetailLoader";
import { useConversationTimelineFollow } from "../lib/useConversationTimelineFollow";
import { useSessionTrash } from "../lib/useSessionTrash";
import type { ClaudeRelocateCandidate } from "../lib/claudeRelocate";
import type {
  ClaudeRelocateResultDto,
  ConversationAgentLink,
  ConversationDetailDto,
  ConversationFocus,
  ConversationQuery,
  ConversationSessionRow,
  Filter,
  SessionCheckupFinding,
  WorkNotesSessionSummary,
} from "../types";
import { ClaudeRelocateDialog } from "./ClaudeRelocateDialog";
import { ConversationCatalog } from "./ConversationCatalog";
import { ConversationDetailView } from "./ConversationDetailView";
import { ConversationPushDialog } from "./ConversationPushDialog";
import { ConversationSummaryDialog } from "./ConversationSummaryDialog";
import { ConversationSummaryViewDialog } from "./ConversationSummaryViewDialog";
import { SessionCheckupPanel } from "./SessionCheckupPanel";
import { SessionTrashPanel } from "./SessionTrashPanel";
import { SessionTrashPreviewDialog } from "./SessionTrashPreviewDialog";
import { Segmented } from "./ui/Segmented";
import { t } from "../i18n/index";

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
    reload: reloadCatalog,
  } = useConversationCatalog({ filter, revision, onError });
  const [navigation, setNavigation] = useState(initialConversationNavigationState);
  const [recordsView, setRecordsView] = useState<"catalog" | "checkup" | "trash">("catalog");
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
  const handleTrashMutated = useCallback(() => {
    reloadCatalog();
    onSessionsMutated?.();
  }, [reloadCatalog, onSessionsMutated]);
  const trash = useSessionTrash({
    revision,
    rows: pageData.rows,
    catalogQuery,
    onMutated: handleTrashMutated,
    onError,
  });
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
  const [relocateCandidates, setRelocateCandidates] = useState<ClaudeRelocateCandidate[] | null>(
    null,
  );
  const [relocateNotice, setRelocateNotice] = useState<string | null>(null);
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

  const onDetailEscapeRef = useRef(closeDetail);
  useEffect(() => {
    onDetailEscapeRef.current = navigation.frames.length > 1 ? backToParent : closeDetail;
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
      if (!consumeEscape(event)) {
        return;
      }
      onDetailEscapeRef.current();
    }
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [selectedKey]);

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

  const linkedParent = loader.detail?.agent_relations.parent;
  const directParent = linkedParent?.status === "linked" ? linkedParent.session : null;

  const view = selected ? (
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
      onBack={navigation.frames.length > 1 ? backToParent : () => {
        if (directParent) loadDetail(directParent);
        else closeDetail();
      }}
      onExport={(format) => void exportConversation(format)}
      onSummarize={() => {
        setViewTarget(null);
        setSummaryTarget(loader.detail?.session ?? selected);
      }}
      onViewSummary={() => {
        setSummaryTarget(null);
        setViewTarget(loader.detail?.session ?? selected);
      }}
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
  ) : (
    <div className="conversation-records">
      <div className="conversation-records-switch">
        <Segmented
          ariaLabel={t("对话记录视图")}
          value={recordsView === "trash" ? "catalog" : recordsView}
          options={[
            { value: "catalog", label: t("目录") },
            { value: "checkup", label: t("会话体检") },
          ]}
          onChange={setRecordsView}
        />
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
          onSummarize={(row) => {
            setViewTarget(null);
            setSummaryTarget(row);
          }}
          onViewSummary={(row) => {
            setSummaryTarget(null);
            setViewTarget(row);
          }}
          sources={conversationSourcesFromUsageFilter(filter.sources)}
          relocateNotice={relocateNotice}
          onRelocateCandidates={(candidates) => {
            if (candidates.length > 0) {
              setRelocateNotice(null);
              setRelocateCandidates(candidates);
            }
          }}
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
      {pushOpen ? (
        <ConversationPushDialog
          filter={filter}
          onClose={() => setPushOpen(false)}
          onOpenSettings={() => onOpenRemoteServerSettings?.()}
        />
      ) : null}
      {summaryTarget ? (
        <ConversationSummaryDialog
          session={summaryTarget}
          onClose={() => setSummaryTarget(null)}
          onGenerated={(summaries) => {
            const next = { ...summaryTarget, work_notes_summaries: summaries };
            applySummaries(summaryTarget, summaries);
            setSummaryTarget(null);
            setViewTarget(next);
          }}
        />
      ) : null}
      {viewTarget ? (
        <ConversationSummaryViewDialog
          session={viewTarget}
          onClose={() => setViewTarget(null)}
        />
      ) : null}
      {trash.previewOpen ? (
        <SessionTrashPreviewDialog
          targets={trash.selectedTargets}
          onClose={trash.closePreview}
          onMoved={trash.handleMoveCompleted}
        />
      ) : null}
      {relocateCandidates ? (
        <ClaudeRelocateDialog
          candidates={relocateCandidates}
          onClose={() => setRelocateCandidates(null)}
          onRelocated={(result: ClaudeRelocateResultDto) => {
            setRelocateCandidates(null);
            setRelocateNotice(
              t("已迁移 Claude Code 项目会话至 {v0}（{v1} 场会话、{v2} 条用量记录已同步改键，原件已保留字节级备份）", {
                v0: result.target_project_path,
                v1: result.affected_sessions,
                v2: result.table_counts.usage_records,
              }),
            );
            reloadCatalog();
            onSessionsMutated?.();
          }}
        />
      ) : null}
    </>
  );
}
