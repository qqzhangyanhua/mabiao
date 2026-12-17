import { SessionCommitAttribution } from "./CommitAttribution";
import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Icon } from "../icons";
import {
  contextManifestSummary,
} from "../lib/conversationContext";
import {
  formatEventCountLabel,
  isFindInPageShortcut,
} from "../lib/conversationEventSearch";
import { subagentLinks } from "../lib/conversationAgentLinks";
import type { ConversationDetailTab } from "../lib/conversationNavigation";
import {
  buildTurnOutlineItems,
  loadToolsMode,
  saveToolsMode,
  type ConversationToolsMode,
} from "../lib/conversationSplitPrefs";
import {
  activeTurnIndexForSequence,
  resolveTurnAnchors,
  stepTurnIndex,
  supportsTurnNavigation,
} from "../lib/conversationTurnNav";
import { useConversationEventSearch } from "../lib/useConversationEventSearch";
import type { ConversationTimelineFollow } from "../lib/useConversationTimelineFollow";
import type {
  ConversationAgentLink,
  ConversationDetailDto,
  ConversationEvent,
  ConversationEventCategory,
  ConversationSessionRow,
} from "../types";
import { ConversationDetailFileNotice, ConversationLineageBanners } from "./ConversationAgentBranch";
import { ConversationContextManifestPanel } from "./ConversationContextManifest";
import { ConversationDetailHead } from "./ConversationDetailHead";
import { ConversationEventToolbar } from "./ConversationEventToolbar";
import { ConversationJumpBar } from "./ConversationJumpBar";
import { ConversationTimeline } from "./ConversationTimeline";
import { ConversationUsageTable } from "./ConversationUsageTable";
import { CursorSessionDetail } from "./CursorSessionDetail";
import { EmptyState } from "./EmptyState";
import type {
  ConversationExportFormat,
  ConversationSessionNavProps,
  ConversationTurnNavProps,
} from "./type";
import { Button } from "./ui/Button";
import { Segmented } from "./ui/Segmented";
import { SideDrawer, SideDrawerToolbar } from "./ui/SideDrawer";
import { t } from "../i18n/index";

const DETAIL_TABS: { value: ConversationDetailTab; label: string }[] = [
  { value: "events", label: "完整事件" },
  { value: "usage", label: "用量明细" },
  { value: "attribution", label: "产出归因" },
];
const BEHAVIOR_TAB: { value: ConversationDetailTab; label: string } = {
  value: "behavior",
  label: "行为统计",
};

export function ConversationDetailView({
  session,
  detail,
  detailTab,
  detailLoading,
  detailError,
  detailFileAvailable,
  pollError,
  breadcrumb,
  parentAvailable,
  expandedRelationshipIds,
  matchFocus,
  contextFocusKey: contextFocusKeyProp = null,
  usageIdentity,
  exportFormat,
  exportStatus,
  exportError,
  follow,
  splitMode = false,
  masterCollapsed = false,
  onToggleMasterCollapsed,
  focusMode = false,
  onToggleFocusMode,
  sessionNav = null,
  onBack,
  onExport,
  onSummarize,
  onViewSummary,
  onTabChange,
  onRetry,
  onToggleChild,
  onOpenChild,
  onOpenSession,
  onError,
}: {
  session: ConversationSessionRow;
  detail: ConversationDetailDto | null;
  detailTab: ConversationDetailTab;
  detailLoading: boolean;
  detailError: string | null;
  detailFileAvailable: boolean;
  pollError: string | null;
  breadcrumb: string | null;
  parentAvailable: boolean;
  expandedRelationshipIds: string[];
  matchFocus: {
    eventId: string;
    sequence: number;
    snippet: string | null;
    query: string;
  } | null;
  contextFocusKey?: string | null;
  usageIdentity: string;
  exportFormat: ConversationExportFormat | null;
  exportStatus: string | null;
  exportError: boolean;
  follow: ConversationTimelineFollow;
  splitMode?: boolean;
  masterCollapsed?: boolean;
  onToggleMasterCollapsed?: () => void;
  focusMode?: boolean;
  onToggleFocusMode?: () => void;
  sessionNav?: ConversationSessionNavProps | null;
  onBack: () => void;
  onExport: (format: ConversationExportFormat) => void;
  onSummarize: () => void;
  onViewSummary: () => void;
  onTabChange: (tab: ConversationDetailTab) => void;
  onRetry: () => void;
  onToggleChild: (link: ConversationAgentLink) => void;
  onOpenChild: (link: ConversationAgentLink) => void;
  onOpenSession?: (session: ConversationSessionRow) => void;
  onError?: (error: unknown) => void;
}) {
  const [usageIdentitySeen, setUsageIdentitySeen] = useState("");
  const [usageTotal, setUsageTotal] = useState<number | null>(null);
  const [contextFocusKey, setContextFocusKey] = useState<string | null>(contextFocusKeyProp);
  const [contextDrawerOpen, setContextDrawerOpen] = useState<boolean>(Boolean(contextFocusKeyProp));
  const [toolsMode, setToolsModeState] = useState<ConversationToolsMode>(loadToolsMode);
  const [category, setCategory] = useState<ConversationEventCategory>("all");
  const [filteredTotal, setFilteredTotal] = useState<number | null>(null);
  const [loadedEvents, setLoadedEvents] = useState<readonly ConversationEvent[]>([]);
  const [visibleSequence, setVisibleSequence] = useState<number | null>(null);
  const [lastSearchJumpToken, setLastSearchJumpToken] = useState(0);
  const [focusSession, setFocusSession] = useState(`${session.source}:${session.session_id}`);
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const contextDrawerTitleId = useId();
  const pinTimelineLayout = follow.pinTimelineLayout;
  const sessionKey = `${session.source}:${session.session_id}`;

  function handleToolsModeChange(next: ConversationToolsMode) {
    setToolsModeState(next);
    saveToolsMode(next);
  }

  if (usageIdentity !== usageIdentitySeen) {
    setUsageIdentitySeen(usageIdentity);
    setUsageTotal(null);
  }
  if (focusSession !== sessionKey) {
    setFocusSession(sessionKey);
    setContextFocusKey(contextFocusKeyProp);
    setContextDrawerOpen(Boolean(contextFocusKeyProp));
    setCategory("all");
    setFilteredTotal(null);
    setLoadedEvents([]);
    setVisibleSequence(null);
    setLastSearchJumpToken(0);
  } else if (contextFocusKeyProp && contextFocusKeyProp !== contextFocusKey) {
    setContextFocusKey(contextFocusKeyProp);
    setContextDrawerOpen(true);
  }

  const eventSearch = useConversationEventSearch({
    source: session.source,
    sessionId: session.session_id,
    category,
  });

  if (eventSearch.jumpToken !== lastSearchJumpToken) {
    setLastSearchJumpToken(eventSearch.jumpToken);
    if (eventSearch.hasQuery && eventSearch.activeHit) {
      setVisibleSequence(eventSearch.activeHit.sequence);
    }
  }

  function handleCategoryChange(nextCategory: ConversationEventCategory) {
    if (nextCategory === category) {
      return;
    }
    setCategory(nextCategory);
    setFilteredTotal(null);
    if (nextCategory !== "all") {
      follow.captureTimelineAnchor();
    }
  }

  const handleRevealContextItem = useCallback((itemKey: string) => {
    setContextFocusKey(itemKey);
    setContextDrawerOpen(true);
  }, []);

  useEffect(() => {
    if (!detail || detailTab !== "events") {
      return;
    }
    function onKeyDown(event: KeyboardEvent) {
      if (!isFindInPageShortcut(event)) {
        return;
      }
      if (document.querySelector('[role="dialog"][aria-modal="true"]')) {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      searchInputRef.current?.focus();
      searchInputRef.current?.select();
    }
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [detail, detailTab]);

  useLayoutEffect(() => {
    if (!detail || detailTab !== "events" || category !== "all") {
      return;
    }
    return pinTimelineLayout();
  }, [category, detail, detailTab, pinTimelineLayout]);

  const detailTurnAnchors = detail?.turn_anchors;
  const turnAnchors = useMemo(
    () => resolveTurnAnchors(detailTurnAnchors, loadedEvents),
    [detailTurnAnchors, loadedEvents],
  );
  const turnOutlineItems = useMemo(
    () => buildTurnOutlineItems(turnAnchors, loadedEvents),
    [turnAnchors, loadedEvents],
  );
  const effectiveVisibleSequence =
    visibleSequence ??
    (category === "all" && !eventSearch.hasQuery && matchFocus ? matchFocus.sequence : null);
  const activeTurnIndex = activeTurnIndexForSequence(turnAnchors, effectiveVisibleSequence);
  const turnNavEnabled = supportsTurnNavigation(category);

  function handleJumpToTurn(targetIndex: number) {
    if (!turnNavEnabled || targetIndex < 0 || targetIndex >= turnAnchors.length) {
      return;
    }
    const target = turnAnchors[targetIndex];
    if (!target) {
      return;
    }
    follow.captureTimelineAnchor();
    setVisibleSequence(target.sequence);
    void follow.timelineApiRef.current?.jumpToEvent(target.event_id, target.sequence);
  }

  function handleStepTurn(delta: 1 | -1) {
    if (!turnNavEnabled || turnAnchors.length === 0) {
      return;
    }
    const nextIndex = stepTurnIndex(activeTurnIndex, turnAnchors.length, delta);
    if (nextIndex === activeTurnIndex) {
      return;
    }
    handleJumpToTurn(nextIndex);
  }

  function handleJumpEdge(edge: "top" | "bottom") {
    if (edge === "top") {
      setVisibleSequence(turnAnchors[0]?.sequence ?? null);
    } else {
      setVisibleSequence(turnAnchors[turnAnchors.length - 1]?.sequence ?? null);
    }
    void follow.jumpTimeline(edge);
  }

  const turnNav: ConversationTurnNavProps = {
    activeTurnIndex,
    totalTurns: turnAnchors.length,
    enabled: turnNavEnabled,
    canPrev: turnNavEnabled && activeTurnIndex > 0,
    canNext: turnNavEnabled && activeTurnIndex >= 0 && activeTurnIndex < turnAnchors.length - 1,
    onPrev: () => handleStepTurn(-1),
    onNext: () => handleStepTurn(1),
    items: turnOutlineItems,
    onJumpToTurn: handleJumpToTurn,
  };

  const activeCatalogFocus = category === "all" && !eventSearch.hasQuery ? matchFocus : null;
  const highlightEventId = eventSearch.hasQuery
    ? (eventSearch.activeHit?.event_id ?? null)
    : (activeCatalogFocus?.eventId ?? null);
  const highlightSequence = eventSearch.hasQuery ? (eventSearch.activeHit?.sequence ?? null) : null;
  const highlightToken = eventSearch.hasQuery ? eventSearch.jumpToken : 0;
  const highlightQuery = eventSearch.hasQuery
    ? eventSearch.trimmedQuery
    : (activeCatalogFocus?.query ?? null);
  const highlightSnippet = eventSearch.hasQuery
    ? (eventSearch.activeHit?.snippet ?? null)
    : (activeCatalogFocus?.snippet ?? null);

  const manifest = detail?.context_manifest ?? null;
  const manifestSummary = manifest ? contextManifestSummary(manifest) : "";
  const noiseCount = manifest
    ? manifest.items.filter((item) => item.is_noise === true).length
    : 0;

  return (
    <div className="conversation-detail-view">
      <ConversationDetailHead
        session={session}
        fileAvailable={detailFileAvailable}
        breadcrumb={breadcrumb}
        parentAvailable={parentAvailable}
        exportFormat={exportFormat}
        exportStatus={exportStatus}
        exportError={exportError}
        exportDisabled={!detailFileAvailable || !detail}
        rawExportUnavailable={detail?.raw_export_unavailable}
        resume={detail?.resume}
        splitMode={splitMode}
        masterCollapsed={masterCollapsed}
        onToggleMasterCollapsed={onToggleMasterCollapsed}
        focusMode={focusMode}
        onToggleFocusMode={onToggleFocusMode}
        sessionNav={sessionNav}
        onBack={onBack}
        onExport={onExport}
        onSummarize={onSummarize}
        onViewSummary={onViewSummary}
      />

      <section
        className={
          detailTab === "events"
            ? "conversation-detail-body is-events-tab"
            : "conversation-detail-body"
        }
        aria-busy={detailLoading}
      >
        <div className="conversation-detail-tabs">
          <Segmented
            value={detailTab}
            options={detail?.cursor_behavior ? [...DETAIL_TABS, BEHAVIOR_TAB] : DETAIL_TABS}
            disabled={detailLoading || Boolean(detailError)}
            ariaLabel={t("对话详情视图")}
            onChange={onTabChange}
          />
          <div className="conversation-detail-tabs-meta">
            {manifest ? (
              <button
                type="button"
                className={[
                  "conversation-context-trigger",
                  contextDrawerOpen ? "is-open" : "",
                  noiseCount > 0 ? "has-noise" : "",
                ]
                  .filter(Boolean)
                  .join(" ")}
                aria-expanded={contextDrawerOpen}
                aria-label={t("打开上下文清单")}
                title={manifestSummary}
                onClick={() => setContextDrawerOpen(true)}
              >
                <Icon name="layers" size={12} />
                <span>{t("上下文")}</span>
                {noiseCount > 0 ? (
                  <span className="conversation-context-noise-pill">
                    {t("噪音 {v0}", { v0: noiseCount })}
                  </span>
                ) : null}
              </button>
            ) : null}
            {detail && detailTab !== "attribution" ? (
              <span className="muted conversation-detail-count">
                {detailTab === "events"
                  ? formatEventCountLabel(detail.event_count, category, filteredTotal)
                  : detailTab === "behavior"
                    ? t("Cursor 行为聚合")
                    : usageTotal === null
                      ? t("用量明细")
                      : t("{v0} 条记录", { v0: usageTotal })}
              </span>
            ) : null}
          </div>
        </div>
        {!detailFileAvailable ? (
          <ConversationDetailFileNotice source={session.source} hasDetail={Boolean(detail)} />
        ) : null}
        {pollError ? (
          <div className="conversation-detail-notice" role="status">
            <Icon name="alertTriangle" size={16} />
            <div>
              <strong>{t("暂时无法检查最新内容")}</strong>
              <span>
                {pollError}
                {t("；后台将继续重试。")}
              </span>
            </div>
          </div>
        ) : null}
        {detailLoading ? (
          <EmptyState icon="chat" title={t("正在读取原始会话…")} />
        ) : detailError ? (
          <div className="conversation-load-error" role="alert">
            <EmptyState
              icon="alertTriangle"
              tone="warn"
              title={t("无法读取对话详情")}
              hint={detailError}
            />
            <Button onClick={onRetry}>{t("重新读取")}</Button>
          </div>
        ) : detail ? (
          detailTab === "attribution" ? (
            <SessionCommitAttribution
              key={sessionKey}
              source={session.source}
              sessionId={session.session_id}
            />
          ) : detailTab === "usage" ? (
            <ConversationUsageTable
              key={usageIdentity}
              source={session.source}
              sessionId={session.session_id}
              refreshKey={usageIdentity}
              onTotalChange={setUsageTotal}
              onError={onError}
            />
          ) : detailTab === "behavior" && detail.cursor_behavior ? (
            <CursorSessionDetail detail={detail.cursor_behavior} embedded />
          ) : (
            <div className="conversation-events-view">
              <ConversationLineageBanners
                relations={detail.agent_relations}
                onOpenChild={onOpenChild}
                onOpenSession={onOpenSession}
              />
              <ConversationEventToolbar
                category={category}
                onCategoryChange={handleCategoryChange}
                toolsMode={toolsMode}
                onToolsModeChange={handleToolsModeChange}
                query={eventSearch.query}
                hasQuery={eventSearch.hasQuery}
                searching={eventSearch.searching}
                error={eventSearch.error}
                activeIndex={eventSearch.activeIndex}
                totalHits={eventSearch.hits.length}
                inputRef={searchInputRef}
                onQueryChange={eventSearch.setQuery}
                onPrev={eventSearch.goPrev}
                onNext={eventSearch.goNext}
                onClear={eventSearch.clear}
                turnNav={turnNav}
              />
              <ConversationTimeline
                key={`${session.source}:${session.session_id}:${matchFocus?.eventId ?? ""}`}
                source={session.source}
                sessionId={session.session_id}
                revision={detail.revision}
                eventCount={detail.event_count}
                category={category}
                toolsMode={toolsMode}
                agentLinks={subagentLinks(detail.agent_relations.children)}
                expandedRelationshipIds={expandedRelationshipIds}
                followLatest={category === "all" && !eventSearch.hasQuery && follow.atBottom}
                initialSequence={category === "all" ? (matchFocus?.sequence ?? null) : null}
                highlightEventId={highlightEventId}
                highlightSequence={highlightSequence}
                highlightToken={highlightToken}
                highlightQuery={highlightQuery}
                highlightSnippet={highlightSnippet}
                firstUses={detail.context_manifest?.first_uses ?? []}
                onTotalCountChange={setFilteredTotal}
                onRevealContextItem={handleRevealContextItem}
                onToggleChild={onToggleChild}
                onOpenChild={onOpenChild}
                timelineRef={follow.timelineRef}
                timelineApiRef={follow.timelineApiRef}
                onScroll={follow.handleTimelineScroll}
                onWindowChange={follow.handleWindowChange}
                onCaptureScrollAnchor={follow.captureTimelineAnchor}
                onLoadedEventsChange={setLoadedEvents}
                onVisibleSequenceChange={setVisibleSequence}
              />
              <ConversationJumpBar
                atTop={follow.atTop}
                atBottom={follow.atBottom}
                unseenCount={follow.unseenCount}
                onJumpTop={() => handleJumpEdge("top")}
                onJumpBottom={() => handleJumpEdge("bottom")}
                turnNav={turnNav}
              />
            </div>
          )
        ) : null}
      </section>

      {contextDrawerOpen && manifest ? (
        <SideDrawer
          titleId={contextDrawerTitleId}
          drawerClassName="conversation-context-drawer"
          onClose={() => setContextDrawerOpen(false)}
        >
          <section className="side-drawer-content">
            <header className="side-drawer-head">
              <div className="side-drawer-head-top">
                <h2 id={contextDrawerTitleId}>{t("上下文清单")}</h2>
                <SideDrawerToolbar
                  closeLabel={t("关闭上下文清单")}
                  onClose={() => setContextDrawerOpen(false)}
                />
              </div>
              <div className="side-drawer-head-meta">
                <span className="side-drawer-summary muted">{manifestSummary}</span>
              </div>
            </header>
            <div className="side-drawer-body">
              <ConversationContextManifestPanel
                manifest={manifest}
                source={session.source}
                sessionId={session.session_id}
                highlightItemKey={contextFocusKey}
                embedded
              />
            </div>
          </section>
        </SideDrawer>
      ) : null}
    </div>
  );
}
