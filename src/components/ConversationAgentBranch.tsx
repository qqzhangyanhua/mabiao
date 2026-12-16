import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { Icon } from "../icons";
import { branchLinks, subagentLinks } from "../lib/conversationAgentLinks";
import { conversationKey } from "../lib/conversationCache";
import { humanStatus } from "../lib/format";
import type {
  ConversationAgentLink,
  ConversationDetailDto,
  ConversationDetailStateDto,
  ConversationSessionRow,
} from "../types";
import { ConversationTimeline } from "./ConversationTimeline";
import { Spinner } from "./Spinner";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

const AGENT_CAPABILITY_MESSAGES = {
  partial: "部分子代理关系可确定，其余会话保持分离。",
  unavailable: "无法确定子代理关系，相关会话保持独立。",
} as const;

export function ConversationDetailFileNotice({
  source,
  hasDetail,
}: {
  source: string;
  hasDetail: boolean;
}) {
  return (
    <div className="conversation-detail-notice" role="status">
      <Icon name="alertTriangle" size={16} />
      <div>
        <strong>
          {source === "cursor_agent"
            ? t("缺少 Cursor transcript，对话正文不可读取")
            : t("原文件已删除，详情不可继续读取")}
        </strong>
        <span>
          {source === "cursor_agent"
            ? t("仍可查看确定性关联的用量、行为统计与会话状态。")
            : hasDetail
              ? t("当前显示的是已加载快照；文件恢复后将自动更新。")
              : t("仍可查看目录元数据；文件恢复后将自动读取详情。")}
        </span>
      </div>
    </div>
  );
}

export function ConversationLineageBanners({
  relations,
  onOpenChild,
  onOpenSession,
}: {
  relations: ConversationDetailDto["agent_relations"];
  onOpenChild: (link: ConversationAgentLink) => void;
  onOpenSession?: (session: ConversationSessionRow) => void;
}) {
  const branches = branchLinks(relations.children);
  const foldedInto = relations.folded_into ?? null;
  if (relations.capability_status === "complete" && !foldedInto && branches.length === 0) {
    return null;
  }
  return (
    <>
      {relations.capability_status !== "complete" ? (
        <div
          className={`conversation-agent-capability status-${relations.capability_status}`}
          role="status"
        >
          <Icon name="alertTriangle" size={14} />
          <span>{t(AGENT_CAPABILITY_MESSAGES[relations.capability_status])}</span>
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
                <Button variant="text" size="sm" onClick={() => onOpenSession(foldedInto)}>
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
    </>
  );
}

const AGENT_LINK_LABELS = {
  linked: "已关联",
  missing_source: "子会话源不可用",
  unresolved: "无法确定子会话",
  conflict: "关联冲突",
  cycle: "循环关联",
} as const;

export function ConversationAgentBranch({
  link,
  expanded,
  expandedRelationshipIds,
  depth,
  onToggleChild,
  onOpenChild,
}: {
  link: ConversationAgentLink;
  expanded: boolean;
  expandedRelationshipIds: string[];
  depth: number;
  onToggleChild: (link: ConversationAgentLink) => void;
  onOpenChild: (link: ConversationAgentLink) => void;
}) {
  const linkedSession = link.status === "linked" ? link.session : null;
  const controlsId = `agent-timeline-${link.relationship_id.replaceAll(/[^a-zA-Z0-9_-]/g, "-")}`;

  return (
    <section
      className={`conversation-agent-link depth-${Math.min(depth, 3)} status-${link.status}`}
    >
      <div className="conversation-agent-link-head">
        <Button
          variant="icon"
          size="sm"
          onClick={() => onToggleChild(link)}
          disabled={!linkedSession}
          aria-label={expanded ? t("收起子代理时间线") : t("展开子代理时间线")}
          aria-expanded={expanded}
          aria-controls={controlsId}
          title={expanded ? t("收起子代理时间线") : t("展开子代理时间线")}
        >
          <Icon name="chevron" size={13} />
        </Button>
        <div className="conversation-agent-link-title">
          <strong>{linkedSession?.title || link.session_id || t("未解析的子代理")}</strong>
          <span>{t(AGENT_LINK_LABELS[link.status])}</span>
          {link.session_id ? <code>{link.session_id}</code> : null}
        </div>
        {linkedSession ? (
          <Button
            variant="text"
            size="sm"
            onClick={() => onOpenChild(link)}
            data-relationship-id={link.relationship_id}
          >
            {t("打开详情")}</Button>
        ) : null}
      </div>
      {expanded && linkedSession ? (
        <div className="conversation-agent-link-body" id={controlsId}>
          <NestedConversationTimeline
            source={linkedSession.source}
            sessionId={linkedSession.session_id}
            expandedRelationshipIds={expandedRelationshipIds}
            depth={depth}
            onToggleChild={onToggleChild}
            onOpenChild={onOpenChild}
          />
        </div>
      ) : null}
    </section>
  );
}

function NestedConversationTimeline({
  source,
  sessionId,
  expandedRelationshipIds,
  depth,
  onToggleChild,
  onOpenChild,
}: {
  source: string;
  sessionId: string;
  expandedRelationshipIds: string[];
  depth: number;
  onToggleChild: (link: ConversationAgentLink) => void;
  onOpenChild: (link: ConversationAgentLink) => void;
}) {
  const [childDetail, setChildDetail] = useState<ConversationDetailDto | null>(null);
  const [childError, setChildError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void invoke<ConversationDetailDto>("get_conversation_detail", {
      source,
      sessionId,
    })
      .then((detail) => {
        if (!cancelled) {
          setChildDetail(detail);
        }
      })
      .catch((error: unknown) => {
        if (!cancelled) {
          setChildError(humanStatus(error));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [sessionId, source]);

  useEffect(() => {
    if (!childDetail) {
      return;
    }
    let cancelled = false;
    const poll = () => {
      if (typeof document !== "undefined" && document.hidden) {
        return;
      }
      void invoke<ConversationDetailStateDto>("get_conversation_detail_state", {
        source,
        sessionId,
        knownRevision: childDetail.revision,
      })
        .then((state) => {
          if (cancelled || !state.changed || !state.file_available) {
            return;
          }
          return invoke<ConversationDetailDto>("get_conversation_detail", {
            source,
            sessionId,
          }).then((detail) => {
            if (!cancelled) {
              setChildDetail(detail);
            }
          });
        })
        .catch((error: unknown) => {
          if (!cancelled) {
            setChildError(humanStatus(error));
          }
        });
    };
    const timer = window.setInterval(poll, 2_000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [childDetail, sessionId, source]);

  if (childError && !childDetail) {
    return <span className="conversation-inline-error">{childError}</span>;
  }
  if (!childDetail) {
    return (
      <div className="conversation-agent-loading">
        <Spinner size={14} />
      </div>
    );
  }
  return (
    <ConversationTimeline
      key={conversationKey(childDetail.session)}
      source={childDetail.session.source}
      sessionId={childDetail.session.session_id}
      revision={childDetail.revision}
      eventCount={childDetail.event_count}
      agentLinks={subagentLinks(childDetail.agent_relations.children)}
      expandedRelationshipIds={expandedRelationshipIds}
      depth={depth + 1}
      followLatest
      onToggleChild={onToggleChild}
      onOpenChild={onOpenChild}
    />
  );
}
