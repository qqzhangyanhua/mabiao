import { memo, useMemo, useRef, type KeyboardEvent, type PointerEvent } from "react";
import type { SessionEvent } from "../api/types";
import { useI18n } from "../i18n/provider";
import { formatDateTime } from "../lib/format";
import {
  EVENT_KIND_TONE,
  nearestTickId,
  percentFromClientX,
  timelineSpan,
  timelineTicks,
} from "../lib/timeline";
import { cn } from "../lib/cn";
import { panelClass } from "./ui/card";

export const EventTimeline = memo(function EventTimeline({
  events,
  selectedId,
  onSelect,
  startedAt,
  endedAt,
  headingOf,
}: {
  events: SessionEvent[];
  selectedId: string | undefined;
  onSelect: (eventId: string) => void;
  startedAt?: string | null;
  endedAt?: string | null;
  headingOf: (event: SessionEvent) => string;
}) {
  const rail = useRef<HTMLDivElement>(null);
  const { m, locale } = useI18n();

  const { ticks, eventById, indexById, from, to } = useMemo(() => {
    const span = timelineSpan(events, startedAt, endedAt);
    const computedTicks = timelineTicks(events, span);
    const byId = new Map<string, SessionEvent>();
    const idxById = new Map<string, number>();
    let firstAt: string | null = null;
    let lastAt: string | null = null;
    for (let i = 0; i < events.length; i += 1) {
      const ev = events[i];
      if (!ev) continue;
      byId.set(ev.event_id, ev);
      idxById.set(ev.event_id, i);
      if (ev.occurred_at) {
        if (!firstAt) firstAt = ev.occurred_at;
        lastAt = ev.occurred_at;
      }
    }
    return {
      ticks: computedTicks,
      eventById: byId,
      indexById: idxById,
      from: startedAt ?? firstAt,
      to: endedAt ?? lastAt,
    };
  }, [events, startedAt, endedAt]);

  const selected = selectedId ? eventById.get(selectedId) : undefined;
  const index = selectedId ? (indexById.get(selectedId) ?? 0) : 0;

  function pickAt(clientX: number) {
    const box = rail.current?.getBoundingClientRect();
    if (!box) return;
    const id = nearestTickId(ticks, percentFromClientX(clientX, box.width, box.left));
    if (id) onSelect(id);
  }

  function onPointerDown(event: PointerEvent<HTMLDivElement>) {
    event.currentTarget.setPointerCapture(event.pointerId);
    pickAt(event.clientX);
  }

  function onPointerMove(event: PointerEvent<HTMLDivElement>) {
    if (event.buttons === 0) return;
    pickAt(event.clientX);
  }

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (event.key === "ArrowRight" && index < events.length - 1) {
      event.preventDefault();
      const next = events[index + 1];
      if (next) onSelect(next.event_id);
    }
    if (event.key === "ArrowLeft" && index > 0) {
      event.preventDefault();
      const prev = events[index - 1];
      if (prev) onSelect(prev.event_id);
    }
  }

  return (
    <div className={cn(panelClass, "p-4")}>
      <div className="mb-2 flex items-baseline justify-between gap-3 text-xs text-muted-foreground">
        <span className="tabular-nums">{from ? formatDateTime(from, locale) : m.common.noTime}</span>
        <span className="min-w-0 truncate text-center">
          {selected ? headingOf(selected) : m.events.timeline}
          {events.length > 0 ? ` · ${m.events.steps(events.length)}` : ""}
        </span>
        <span className="tabular-nums">{to ? formatDateTime(to, locale) : ""}</span>
      </div>
      {events.length === 0 ? (
        <p className="py-3 text-sm text-muted-foreground">{m.events.noEvents}</p>
      ) : (
        <div
          ref={rail}
          role="slider"
          aria-label={m.events.timeline}
          aria-valuemin={1}
          aria-valuemax={events.length}
          aria-valuenow={index + 1}
          aria-valuetext={selected ? headingOf(selected) : undefined}
          tabIndex={0}
          onKeyDown={onKeyDown}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          className="relative h-12 cursor-ew-resize touch-none rounded-md bg-muted/70 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          <div className="pointer-events-none absolute inset-x-3 top-1/2 h-px -translate-y-1/2 bg-border" />
          {ticks.map((tick) => {
            const event = eventById.get(tick.event_id);
            const active = tick.event_id === selectedId;
            const time = event?.occurred_at ? formatDateTime(event.occurred_at, locale) : "";
            return (
              <div
                key={tick.event_id}
                className="group pointer-events-auto absolute top-1/2 z-[1] -translate-x-1/2 -translate-y-1/2"
                style={{ left: `clamp(6px, ${tick.left}%, calc(100% - 6px))` }}
              >
                <div
                  aria-hidden
                  title={time || (event ? headingOf(event) : tick.kind)}
                  className={cn(
                    "relative rounded-sm",
                    active ? "z-10 h-7 w-0.5 bg-primary" : "h-3 w-px",
                  )}
                  style={active ? undefined : { background: EVENT_KIND_TONE[tick.kind] }}
                >
                  {active && (
                    <span
                      aria-hidden
                      className="absolute -top-1 left-1/2 size-1.5 -translate-x-1/2 rounded-full bg-primary"
                    />
                  )}
                </div>
                {time && (
                  <span className="pointer-events-none absolute -top-6 left-1/2 z-20 -translate-x-1/2 rounded-md bg-popover px-1.5 py-0.5 text-[10px] whitespace-nowrap text-muted-foreground opacity-0 shadow-[var(--shadow-card)] ring-1 ring-border group-hover:opacity-100">
                    {time}
                  </span>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
});
