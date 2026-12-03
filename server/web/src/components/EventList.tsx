import { useState } from "react";
import type { SessionEvent, SessionUsage } from "../api/types";
import type { Catalog } from "../i18n/catalog";
import { useI18n } from "../i18n/provider";
import { groupSessionTurns, sessionStepCount, type SessionChatTurn } from "../lib/events";
import { costOf, type CostMode } from "../lib/cost";
import { formatCost, formatDateTime, formatTokens } from "../lib/format";
import { cn } from "../lib/cn";
import { SafeMarkdown } from "../lib/safeMarkdown";
import { sourceLabel } from "../lib/source";
import { EventTimeline } from "./EventTimeline";
import { SourceIcon } from "./SourceIcon";
import { panelClass } from "./ui/card";
import { UserAvatar } from "./UserAvatar";

function headingOf(event: SessionEvent, copy: Catalog["events"], userLabel: string): string {
  const actor =
    event.actor === "user"
      ? userLabel
      : event.actor === "assistant"
        ? copy.assistant
        : event.actor === "tool"
          ? copy.tool
          : null;
  return [actor, copy[event.kind], event.name].filter(Boolean).join(" · ");
}

function eventDomId(eventId: string): string {
  return `session-event-${eventId}`;
}

function TurnBlock({
  turn,
  source,
  sessionId,
  selectedId,
}: {
  turn: SessionChatTurn;
  source: string;
  sessionId: string;
  selectedId: string | undefined;
}) {
  const { m, locale } = useI18n();
  const steps = sessionStepCount(turn);
  const [stepsOpen, setStepsOpen] = useState(true);
  const user = turn.role === "user";
  const selected = turn.parts.some((part) =>
    part.type === "tools"
      ? part.steps.some(
          (step) => step.call.event_id === selectedId || step.result?.event_id === selectedId,
        )
      : part.event.event_id === selectedId,
  );
  return (
    <li className={cn("flex min-w-0 max-w-full scroll-mt-4 items-start gap-2.5", user && "flex-row-reverse")}>
      <div className="shrink-0">
        {user ? <UserAvatar seed={sessionId} /> : <SourceIcon source={source} size={32} />}
      </div>
      <div
        className={cn(
          "grid min-w-0 gap-1.5",
          user ? "w-fit max-w-[78%]" : "w-full max-w-[92%] flex-1",
          selected && "rounded-xl ring-1 ring-primary/50",
        )}
      >
        <div className={cn("flex items-baseline gap-2", user && "justify-end")}>
          <h3 className="text-sm font-medium">{user ? m.common.user : sourceLabel(source)}</h3>
          <p className="text-xs text-muted-foreground">
            {turn.occurredAt ? formatDateTime(turn.occurredAt, locale) : m.common.noTime}
          </p>
        </div>
        {steps > 0 && (
          <button
            type="button"
            className={cn("w-fit text-xs text-muted-foreground", user && "justify-self-end")}
            aria-expanded={stepsOpen}
            onClick={() => setStepsOpen((open) => !open)}
          >
            {stepsOpen ? m.events.stepsHide(steps) : m.events.stepsShow(steps)}
          </button>
        )}
        <div className={cn("grid min-w-0 gap-2", user && "justify-items-end")}>
          {turn.parts.map((part) => {
            if (part.type === "tools") {
              if (!stepsOpen) return null;
              const names = part.steps
                .map((step) => step.call.name)
                .filter((name): name is string => Boolean(name))
                .slice(0, 3)
                .join(locale === "en" ? ", " : "、");
              return (
                <details key={part.steps[0]?.call.event_id} className="w-full min-w-0 max-w-full text-sm">
                  <summary className="cursor-pointer">
                    {m.events.stepsDone(part.steps.length)}
                    {names ? ` · ${names}` : ""}
                  </summary>
                  <div className="mt-2 space-y-2 border-l border-border pl-3">
                    {part.steps.map((step) => (
                      <div key={step.call.event_id} id={eventDomId(step.call.event_id)}>
                        {step.call.name && (
                          <p className="text-xs text-muted-foreground">{step.call.name}</p>
                        )}
                        {step.call.text && <SafeMarkdown text={step.call.text} />}
                        {step.result?.text && (
                          <div className="text-muted-foreground">
                            <SafeMarkdown text={step.result.text} />
                          </div>
                        )}
                      </div>
                    ))}
                  </div>
                </details>
              );
            }
            const prose = part.type === "prose";
            return (
              <div
                key={part.event.event_id}
                id={eventDomId(part.event.event_id)}
                className={
                  prose
                    ? cn(
                        "w-fit min-w-0 max-w-full rounded-2xl px-3 py-2",
                        user ? "rounded-br-md" : "rounded-bl-md bg-muted",
                      )
                    : undefined
                }
                style={
                  prose && user
                    ? { background: "color-mix(in srgb, #22d3ee 16%, var(--card))" }
                    : undefined
                }
              >
                {part.type === "notice" && (
                  <p className="text-xs text-muted-foreground">{m.events[part.event.kind]}</p>
                )}
                {part.event.text ? (
                  <SafeMarkdown text={part.event.text} />
                ) : (
                  <p className="text-sm text-muted-foreground">{m.events.emptyBody}</p>
                )}
              </div>
            );
          })}
        </div>
      </div>
    </li>
  );
}

export function EventList({
  events,
  usage,
  mode,
  source,
  sessionId,
  startedAt,
  endedAt,
}: {
  events: SessionEvent[];
  usage: SessionUsage;
  mode: CostMode;
  source: string;
  sessionId: string;
  startedAt?: string | null;
  endedAt?: string | null;
}) {
  const { m } = useI18n();
  const [pickedId, setPickedId] = useState<string | undefined>(events[0]?.event_id);
  const selected = events.find((event) => event.event_id === pickedId) ?? events[0];
  const selectedId = selected?.event_id;
  const totals = usage.totals;
  const cost = mode === "unified" ? totals.unified_cost_total : totals.cost_snapshot_total;

  function select(eventId: string) {
    setPickedId(eventId);
    const node = document.getElementById(eventDomId(eventId));
    if (node && typeof node.scrollIntoView === "function") {
      node.scrollIntoView({ block: "nearest" });
    }
  }

  return (
    <div className="min-w-0 space-y-3">
      <section className={cn(panelClass, "p-4 text-sm")}>
        <div className="text-xs text-muted-foreground">
          {m.events.usage(mode === "unified" ? m.cost.unified : m.cost.snapshot)}
        </div>
        <p className="mt-1 tabular-nums">
          {m.events.usageLine(totals.record_count, formatTokens(totals.total_tokens), formatCost(cost))}
        </p>
        {usage.by_model.length > 0 && (
          <ul className="mt-2 space-y-1 text-xs text-muted-foreground">
            {usage.by_model.map((row) => (
              <li key={row.key} className="flex justify-between gap-3">
                <span>{row.label}</span>
                <span className="tabular-nums">
                  {formatTokens(row.total_tokens)} · {formatCost(costOf(row, mode))}
                </span>
              </li>
            ))}
          </ul>
        )}
      </section>

      <EventTimeline
        events={events}
        selectedId={selectedId}
        onSelect={select}
        startedAt={startedAt}
        endedAt={endedAt}
        headingOf={(event) => headingOf(event, m.events, m.common.user)}
      />

      <section className={cn(panelClass, "min-w-0 p-4")}>
        {events.length === 0 ? (
          <p className="py-4 text-sm text-muted-foreground">{m.events.noEvents}</p>
        ) : (
          <ol className="min-w-0 space-y-5">
            {groupSessionTurns(events).map((turn) => (
              <TurnBlock
                key={turn.id}
                turn={turn}
                source={source}
                sessionId={sessionId}
                selectedId={selectedId}
              />
            ))}
          </ol>
        )}
      </section>
    </div>
  );
}
