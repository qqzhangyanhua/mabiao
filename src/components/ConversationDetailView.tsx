import { SessionCommitAttribution } from "./CommitAttribution";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Icon } from "../icons";
import {
  formatEventCountLabel,
  isFindInPageShortcut,
} from "../lib/conversationEventSearch";
import { branchLinks, subagentLinks } from "../lib/conversationAgentLinks";
import type { ConversationDetailTab } from "../lib/conversationNavigation";
import { useConversationEventSearch } from "../lib/useConversationEventSearch";
import type { ConversationTimelineFollow } from "../lib/useConversationTimelineFollow";
import type {
  ConversationAgentLink,
  ConversationDetailDto,
  ConversationEventCategory,
  ConversationSessionRow,
} from "../types";
import { ConversationContextManifestPanel } from "./ConversationContextManifest";
import { ConversationDetailHead } from "./ConversationDetailHead";
import { ConversationEventToolbar } from "./ConversationEventToolbar";
import { ConversationJumpBar } from "./ConversationJumpBar";
import { ConversationTimeline } from "./ConversationTimeline";
import { ConversationUsageTable } from "./ConversationUsageTable";
import { CursorSessionDetail } from "./CursorSessionDetail";
import { EmptyState } from "./EmptyState";
import type { ConversationExportFormat } from "./type";
import { Button } from "./ui/Button";
import { Segmented } from "./ui/Segmented";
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

const AGENT_CAPABILITY_MESSAGES = {
  partial: "部分子代理关系可确定，其余会话保持分离。",
  unavailable: "无法确定子代理关系，相关会话保持独立。",
} as const;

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
  const [category, setCategory] = useState<ConversationEventCategory>("all");
  const [filteredTotal, setFilteredTotal] = useState<number | null>(null);
  const [focusSession, setFocusSession] = useState(`${session.source}:${session.session_id}`);
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const pinTimelineLayout = follow.pinTimelineLayout;
  const sessionKey = `${session.source}:${session.session_id}`;
  if (usageIdentity !== usageIdentitySeen) {
    setUsageIdentitySeen(usageIdentity);
    setUsageTotal(null);
  }
  if (focusSession !== sessionKey) {
    setFocusSession(sessionKey);
    setContextFocusKey(contextFocusKeyProp);
    setCategory("all");
    setFilteredTotal(null);
  } else if (contextFocusKeyProp && contextFocusKeyProp !== contextFocusKey) {
    setContextFocusKey(contextFocusKeyProp);
  }

  const eventSearch = useConversationEventSearch({
    source: session.source,
    sessionId: session.session_id,
    category,
  });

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

  const branches = detail ? branchLinks(detail.agent_relations.children) : [];
  const foldedInto = detail?.agent_relations.folded_into ?? null;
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
        onBack={onBack}
        onExport={onExport}
        onSummarize={onSummarize}
        onViewSummary={onViewSummary}
      />

      <section className="conversation-detail-body" aria-busy={detailLoading}>
        <div className="conversation-detail-tabs">
          <Segmented
            value={detailTab}
            options={detail?.cursor_behavior ? [...DETAIL_TABS, BEHAVIOR_TAB] : DETAIL_TABS}
            disabled={detailLoading || Boolean(detailError)}
            ariaLabel={t("对话详情视图")}
            onChange={onTabChange}
          />
          {detail && detailTab !== "attribution" ? (
            <span className="muted">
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
        {!detailFileAvailable ? (
          <div className="conversation-detail-notice" role="status">
            <Icon name="alertTriangle" size={16} />
            <div>
              <strong>
                {session.source === "cursor_agent"
                  ? t("缺少 Cursor transcript，对话正文不可读取")
                  : t("原文件已删除，详情不可继续读取")}
              </strong>
              <span>
                {session.source === "cursor_agent"
                  ? t("仍可查看确定性关联的用量、行为统计与会话状态。")
                  : detail
                    ? t("当前显示的是已加载快照；文件恢复后将自动更新。")
                    : t("仍可查看目录元数据；文件恢复后将自动读取详情。")}
              </span>
            </div>
          </div>
        ) : null}
        {detail?.context_manifest ? (
          <ConversationContextManifestPanel
            manifest={detail.context_manifest}
            source={session.source}
            sessionId={session.session_id}
            highlightItemKey={contextFocusKey}
          />
        ) : null}
        {pollError ? (
          <div className="conversation-detail-notice" role="status">
            <Icon name="alertTriangle" size={16} />
            <div>
              <strong>{t("暂时无法检查最新内容")}</strong>
              <span>{pollError}{t("；后台将继续重试。")}</span>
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
            <SessionCommitAttribution key={sessionKey} source={session.source} sessionId={session.session_id} />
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
              {detail.agent_relations.capability_status !== "complete" ? (
                <div
                  className={`conversation-agent-capability status-${detail.agent_relations.capability_status}`}
                  role="status"
                >
                  <Icon name="alertTriangle" size={14} />
                  <span>
                    {t(AGENT_CAPABILITY_MESSAGES[detail.agent_relations.capability_status])}
                  </span>
                </div>
              ) : null}
              {foldedInto ? (
                <section className="conversation-branches" aria-label={t("已并入完整会话")}>
                  <header>
                    <strong>{t("已并入完整会话")}</strong>
                    <span className="muted">
                      {t("这场会话的内容全部包含在一场更长的会话里，目录只列那一场。")}
                    </span>
                  </header>
                  <ul>
                    <li>
                      <span className="conversation-branch-title">
                        {foldedInto.title || foldedInto.session_id}
                      </span>
                      <code>{foldedInto.session_id}</code>
                      {onOpenSession ? (
                        <Button
                          variant="text"
                          size="sm"
                          onClick={() => onOpenSession(foldedInto)}
                        >
                          {t("打开完整会话")}
                        </Button>
                      ) : null}
                    </li>
                  </ul>
                </section>
              ) : null}
              {branches.length > 0 ? (
                <section className="conversation-branches" aria-label={t("分支会话")}>
                  <header>
                    <strong>{t("分支会话")}</strong>
                    <span className="muted">
                      {t("从这段历史分叉出去的会话，各自单列在目录里。")}
                    </span>
                  </header>
                  <ul>
                    {branches.map((link) => (
                      <li key={link.relationship_id}>
                        <span className="conversation-branch-title">
                          {link.session?.title || link.session_id}
                        </span>
                        {link.session_id ? <code>{link.session_id}</code> : null}
                        {link.session ? (
                          <Button
                            variant="text"
                            size="sm"
                            onClick={() => onOpenChild(link)}
                            data-relationship-id={link.relationship_id}
                          >
                            {t("打开详情")}
                          </Button>
                        ) : null}
                      </li>
                    ))}
                  </ul>
                </section>
              ) : null}
              <ConversationEventToolbar
                category={category}
                onCategoryChange={handleCategoryChange}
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
              />
              <ConversationTimeline
                key={`${session.source}:${session.session_id}:${matchFocus?.eventId ?? ""}`}
                source={session.source}
                sessionId={session.session_id}
                revision={detail.revision}
                eventCount={detail.event_count}
                category={category}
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
                onRevealContextItem={setContextFocusKey}
                onToggleChild={onToggleChild}
                onOpenChild={onOpenChild}
                timelineRef={follow.timelineRef}
                timelineApiRef={follow.timelineApiRef}
                onScroll={follow.handleTimelineScroll}
                onWindowChange={follow.handleWindowChange}
                onCaptureScrollAnchor={follow.captureTimelineAnchor}
              />
              <ConversationJumpBar
                atTop={follow.atTop}
                atBottom={follow.atBottom}
                unseenCount={follow.unseenCount}
                onJumpTop={() => void follow.jumpTimeline("top")}
                onJumpBottom={() => void follow.jumpTimeline("bottom")}
              />
            </div>
          )
        ) : null}
      </section>
    </div>
  );
}
