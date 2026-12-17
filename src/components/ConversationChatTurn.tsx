import { useEffect, useRef, useState, type ReactNode } from "react";
import { Icon } from "../icons";
import { chatStepCount, type ChatPart, type ChatToolStep, type ChatTurn } from "../lib/conversationChat";
import {
  actorLabel,
  compactionBoundaryLabel,
  promptOriginLabel,
} from "../lib/conversationEventDisplay";
import { conversationSourceLabel } from "../lib/conversationDisplay";
import type { ConversationToolsMode } from "../lib/conversationSplitPrefs";
import { formatClock } from "../lib/format";
import { HighlightedSnippet } from "../lib/highlightMatch";
import type { ConversationAgentLink, ConversationEventContentDto } from "../types";
import { ConversationEventItem } from "./ConversationEventItem";
import { SourceIcon } from "./SourceIcon";
import { UserAvatar } from "./UserAvatar";
import { t } from "../i18n/index";

function clockLabel(iso: string | null): string {
  const full = formatClock(iso);
  const time = full.split(" ")[1];
  return time || full;
}

function stepNames(steps: ChatToolStep[]): string {
  const names = steps.map((step) => step.call.name || step.result?.name).filter(Boolean);
  return names.slice(0, 3).join(t("、"));
}

function turnCopyText(turn: ChatTurn): string {
  const chunks: string[] = [];
  for (const part of turn.parts) {
    if (part.type === "prose" && part.event.text?.trim()) {
      chunks.push(part.event.text.trim());
    }
  }
  return chunks.join("\n\n");
}

function ToolRun({
  steps,
  source,
  sessionId,
  toolsMode,
  highlightEventId,
  highlightQuery,
  highlightSnippet,
  onEventContentLoaded,
}: {
  steps: ChatToolStep[];
  source: string;
  sessionId: string;
  toolsMode: ConversationToolsMode;
  highlightEventId: string | null;
  highlightQuery: string | null;
  highlightSnippet: string | null;
  onEventContentLoaded: (content: ConversationEventContentDto) => void;
}) {
  const names = stepNames(steps);
  const hasError = steps.some(
    (step) => step.call.kind === "error" || step.result?.kind === "error",
  );
  const containsHighlight =
    highlightEventId !== null &&
    steps.some(
      (step) =>
        step.call.event_id === highlightEventId || step.result?.event_id === highlightEventId,
    );
  const defaultOpen = containsHighlight || toolsMode === "expanded";
  const [open, setOpen] = useState(defaultOpen);
  const [seenToolsMode, setSeenToolsMode] = useState(toolsMode);
  const [lastHighlight, setLastHighlight] = useState<string | null>(
    containsHighlight ? highlightEventId : null,
  );
  if (seenToolsMode !== toolsMode) {
    setSeenToolsMode(toolsMode);
    setOpen(containsHighlight || toolsMode === "expanded");
  }
  if (containsHighlight && highlightEventId !== lastHighlight) {
    setLastHighlight(highlightEventId);
    setOpen(true);
  }
  return (
    <details
      className={hasError ? "conversation-chat-op is-error" : "conversation-chat-op"}
      open={open}
      onToggle={(event) => setOpen(event.currentTarget.open)}
    >
      <summary>
        <span
          className={hasError ? "conversation-chat-check is-error" : "conversation-chat-check"}
          aria-hidden
        >
          <Icon name={hasError ? "alertTriangle" : "check"} size={11} />
        </span>
        <span>
          {t("完成了")} {steps.length} {t("步操作")}
        </span>
        {names ? <span className="conversation-chat-op-names">{names}</span> : null}
        {hasError ? <span className="conversation-chat-op-err">{t("包含错误")}</span> : null}
        <Icon name="chevron" size={12} className="conversation-chat-chevron" />
      </summary>
      <div className="conversation-chat-op-body">
        {steps.map((step) => {
          const callHighlighted = step.call.event_id === highlightEventId;
          return (
            <div key={step.call.event_id} className="conversation-chat-op-step">
              <strong>
                {callHighlighted && highlightQuery && step.call.name ? (
                  <HighlightedSnippet text={step.call.name} query={highlightQuery} />
                ) : (
                  step.call.name || t("操作")
                )}
              </strong>
              <ConversationEventItem
                event={step.call}
                source={source}
                sessionId={sessionId}
                chrome="body"
                highlighted={callHighlighted}
                highlightQuery={callHighlighted ? highlightQuery : null}
                highlightSnippet={callHighlighted ? highlightSnippet : null}
                onEventContentLoaded={onEventContentLoaded}
              />
              {step.result ? (
                <ConversationEventItem
                  event={step.result}
                  source={source}
                  sessionId={sessionId}
                  chrome="body"
                  highlighted={step.result.event_id === highlightEventId}
                  highlightQuery={step.result.event_id === highlightEventId ? highlightQuery : null}
                  highlightSnippet={
                    step.result.event_id === highlightEventId ? highlightSnippet : null
                  }
                  onEventContentLoaded={onEventContentLoaded}
                />
              ) : null}
            </div>
          );
        })}
      </div>
    </details>
  );
}

function PartBody({
  part,
  source,
  sessionId,
  toolsMode,
  highlightEventId,
  highlightQuery,
  highlightSnippet,
  onEventContentLoaded,
}: {
  part: ChatPart;
  source: string;
  sessionId: string;
  toolsMode: ConversationToolsMode;
  highlightEventId: string | null;
  highlightQuery: string | null;
  highlightSnippet: string | null;
  onEventContentLoaded: (content: ConversationEventContentDto) => void;
}) {
  if (part.type === "tools") {
    return (
      <ToolRun
        steps={part.steps}
        source={source}
        sessionId={sessionId}
        toolsMode={toolsMode}
        highlightEventId={highlightEventId}
        highlightQuery={highlightQuery}
        highlightSnippet={highlightSnippet}
        onEventContentLoaded={onEventContentLoaded}
      />
    );
  }
  if (part.type === "boundary") {
    return (
      <div className="conversation-compaction-boundary" role="separator">
        <span>{compactionBoundaryLabel(part.event)}</span>
      </div>
    );
  }
  const event = part.event;
  return (
    <div className={part.type === "notice" ? "conversation-chat-notice" : undefined}>
      {part.type === "notice" ? (
        <span className={`conversation-chat-notice-label kind-${event.kind}`}>
          {event.kind === "error"
            ? t("错误")
            : event.kind === "plan"
              ? t("计划")
              : event.kind === "model_change"
                ? t("切换模型")
                : t("状态")}
        </span>
      ) : null}
      <ConversationEventItem
        event={event}
        source={source}
        sessionId={sessionId}
        chrome="body"
        highlighted={event.event_id === highlightEventId}
        highlightQuery={event.event_id === highlightEventId ? highlightQuery : null}
        highlightSnippet={event.event_id === highlightEventId ? highlightSnippet : null}
        onEventContentLoaded={onEventContentLoaded}
      />
    </div>
  );
}

export function ConversationChatTurn({
  turn,
  source,
  sessionId,
  toolsMode = "compact",
  highlightEventId,
  highlightQuery,
  highlightSnippet,
  onEventContentLoaded,
  linksFor,
  renderLinks,
}: {
  turn: ChatTurn;
  source: string;
  sessionId: string;
  toolsMode?: ConversationToolsMode;
  highlightEventId: string | null;
  highlightQuery: string | null;
  highlightSnippet: string | null;
  onEventContentLoaded: (content: ConversationEventContentDto) => void;
  linksFor: (eventId: string) => ConversationAgentLink[];
  renderLinks: (links: ConversationAgentLink[]) => ReactNode;
}) {
  const steps = chatStepCount(turn);
  const hasHighlightedTool =
    highlightEventId !== null &&
    turn.parts.some(
      (part) =>
        part.type === "tools" &&
        part.steps.some(
          (step) =>
            step.call.event_id === highlightEventId || step.result?.event_id === highlightEventId,
        ),
    );
  const [stepsOpen, setStepsOpen] = useState(hasHighlightedTool || toolsMode !== "hidden");
  const [seenToolsMode, setSeenToolsMode] = useState(toolsMode);
  const [lastToolHighlight, setLastToolHighlight] = useState<string | null>(
    hasHighlightedTool ? highlightEventId : null,
  );
  const [copied, setCopied] = useState(false);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(
    () => () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
    },
    [],
  );

  if (seenToolsMode !== toolsMode) {
    setSeenToolsMode(toolsMode);
    setStepsOpen(hasHighlightedTool || toolsMode !== "hidden");
  }
  if (hasHighlightedTool && highlightEventId !== lastToolHighlight) {
    setLastToolHighlight(highlightEventId);
    setStepsOpen(true);
  }

  const copyPayload = turnCopyText(turn);
  async function handleCopyTurn() {
    if (!copyPayload) {
      return;
    }
    try {
      await navigator.clipboard.writeText(copyPayload);
      setCopied(true);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = window.setTimeout(() => setCopied(false), 1500);
    } catch {
      setCopied(false);
    }
  }

  const speaker =
    turn.role === "user"
      ? actorLabel("user")
      : turn.role === "system"
        ? t("压缩边界")
        : conversationSourceLabel(source);
  const highlighted = turn.eventIds.includes(highlightEventId ?? "");
  const firstProse = turn.parts.find((part) => part.type === "prose");
  const originLabel =
    turn.role === "user" && firstProse?.type === "prose"
      ? promptOriginLabel(firstProse.event.prompt_origin)
      : null;
  const boundary =
    turn.role === "system" ? turn.parts.find((part) => part.type === "boundary") : null;
  const showFoldButton = steps > 1 || (steps > 0 && !stepsOpen);

  if (boundary?.type === "boundary") {
    return (
      <div
        className={["conversation-chat-turn", "is-system", highlighted ? "is-hit" : ""]
          .filter(Boolean)
          .join(" ")}
      >
        <div
          className="conversation-compaction-boundary"
          role="separator"
          data-event-id={boundary.event.event_id}
        >
          <time dateTime={turn.occurredAt ?? undefined}>{clockLabel(turn.occurredAt)}</time>
          <span>{compactionBoundaryLabel(boundary.event)}</span>
        </div>
        {turn.eventIds.flatMap((eventId) => renderLinks(linksFor(eventId)))}
      </div>
    );
  }

  return (
    <article
      className={["conversation-chat-turn", `is-${turn.role}`, highlighted ? "is-hit" : ""]
        .filter(Boolean)
        .join(" ")}
    >
      <div className="conversation-chat-mark">
        {turn.role === "assistant" ? (
          <SourceIcon source={source} size={28} />
        ) : (
          <UserAvatar seed={sessionId} />
        )}
      </div>
      <div className="conversation-chat-main">
        <header className="conversation-chat-speaker">
          <strong>{speaker}</strong>
          {originLabel ? (
            <span
              className="conversation-prompt-origin"
              title={t("非人工输入：{v0}", { v0: originLabel })}
            >
              {originLabel}
            </span>
          ) : null}
          <time dateTime={turn.occurredAt ?? undefined} title={formatClock(turn.occurredAt)}>
            {clockLabel(turn.occurredAt)}
          </time>
          {copyPayload ? (
            <button
              type="button"
              className={copied ? "conversation-turn-copy is-copied" : "conversation-turn-copy"}
              aria-label={copied ? t("已复制") : t("复制本轮内容")}
              title={copied ? t("已复制") : t("复制本轮内容")}
              onClick={() => void handleCopyTurn()}
            >
              <Icon name={copied ? "check" : "copy"} size={11} />
              <span>{copied ? t("已复制") : t("复制")}</span>
            </button>
          ) : null}
        </header>
        {showFoldButton ? (
          <button
            type="button"
            className="conversation-chat-fold"
            aria-expanded={stepsOpen}
            onClick={() => setStepsOpen((open) => !open)}
          >
            <Icon name="chevron" size={12} className="conversation-chat-chevron" />
            {stepsOpen
              ? t("收起 {v0} 个步骤", { v0: steps })
              : t("展开 {v0} 个步骤", { v0: steps })}
          </button>
        ) : null}
        <div className="conversation-chat-parts">
          {turn.parts.map((part, index) => {
            const eventIds = partEventIds(part);
            const links = eventIds.flatMap((eventId) => linksFor(eventId));
            if (part.type === "tools" && !stepsOpen) {
              return links.length > 0 ? (
                <div key={eventIds[0] ?? index}>{renderLinks(links)}</div>
              ) : null;
            }
            return (
              <div
                key={eventIds[0] ?? index}
                className={part.type === "prose" ? "conversation-chat-bubble" : undefined}
              >
                <PartBody
                  part={part}
                  source={source}
                  sessionId={sessionId}
                  toolsMode={toolsMode}
                  highlightEventId={highlightEventId}
                  highlightQuery={highlightQuery}
                  highlightSnippet={highlightSnippet}
                  onEventContentLoaded={onEventContentLoaded}
                />
                {renderLinks(links)}
              </div>
            );
          })}
        </div>
      </div>
    </article>
  );
}

function partEventIds(part: ChatPart): string[] {
  if (part.type === "tools") {
    return part.steps.flatMap((step) =>
      step.result ? [step.call.event_id, step.result.event_id] : [step.call.event_id],
    );
  }
  return [part.event.event_id];
}
