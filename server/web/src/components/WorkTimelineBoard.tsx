import { memo, useCallback, useMemo, useRef, useState, type MouseEvent } from "react";
import type { WorkDay, WorkSegment } from "../api/types";
import { sliceColor } from "../lib/chart";
import { formatCost, formatTokens } from "../lib/format";
import { sourceLabel } from "../lib/source";
import { useI18n } from "../i18n/provider";
import { useHref } from "../view";
import {
  dayStartIso,
  formatClock,
  formatDuration,
  laneCount,
  layoutSegments,
  weekdayLabel,
  type LaneSegment,
} from "../lib/workTimeline";
import { costOf, type CostMode } from "../lib/cost";
import { cn } from "../lib/cn";
import { Empty } from "./Feedback";
import { SourceIcon } from "./SourceIcon";
import { panelClass } from "./ui/card";

const AXIS_HOURS = [0, 3, 6, 9, 12, 15, 18, 21, 24];
/** 夜间（0–6 点、21–24 点）铺淡灰底，一眼分出工作时段。 */
const NIGHT_BANDS: [number, number][] = [
  [0, 6],
  [21, 24],
];
const LANE_HEIGHT = 34;
const TOOLTIP_WIDTH = 260;
const TOOLTIP_HEIGHT = 220;
const TOOLTIP_MARGIN = 14;

function projectOf(segment: WorkSegment, unassigned: string): string {
  return segment.project_name ?? segment.project ?? unassigned;
}

export function WorkTimelineBoard({ days, mode }: { days: WorkDay[]; mode: CostMode }) {
  const href = useHref();
  const { m } = useI18n();
  const [hovered, setHovered] = useState<WorkSegment | null>(null);
  const [tooltipPos, setTooltipPos] = useState<{ x: number; y: number } | null>(null);
  const hoveredRef = useRef<WorkSegment | null>(null);

  const enter = useCallback((event: MouseEvent, item: LaneSegment) => {
    hoveredRef.current = item.segment;
    setHovered(item.segment);
    setTooltipPos({ x: event.clientX, y: event.clientY });
  }, []);

  const move = useCallback((event: MouseEvent) => {
    if (hoveredRef.current) {
      setTooltipPos({ x: event.clientX, y: event.clientY });
    }
  }, []);

  const leave = useCallback(() => {
    hoveredRef.current = null;
    setHovered(null);
    setTooltipPos(null);
  }, []);

  const sources = useMemo(
    () => [...new Set(days.flatMap((day) => day.segments.map((seg) => seg.source)))],
    [days],
  );

  if (days.length === 0) {
    return <Empty>{m.timeline.empty}</Empty>;
  }

  return (
    <div className="flex flex-col gap-4">
      <ul
        aria-label={m.timeline.legend}
        className="flex flex-wrap items-center gap-x-4 gap-y-1.5 text-xs text-muted-foreground"
      >
        {sources.map((source) => (
          <li key={source} className="flex items-center gap-1.5">
            <span
              className="size-2.5 rounded-sm"
              style={{ background: sliceColor(source, 0) }}
              aria-hidden="true"
            />
            {sourceLabel(source)}
          </li>
        ))}
      </ul>
      {days.map((day) => (
        <DayRow
          key={day.day}
          day={day}
          mode={mode}
          sessionHref={href}
          onEnter={enter}
          onMove={move}
          onLeave={leave}
        />
      ))}
      {hovered && tooltipPos ? <SegmentTooltip segment={hovered} pos={tooltipPos} mode={mode} /> : null}
    </div>
  );
}

const DayRow = memo(function DayRow({
  day,
  mode,
  sessionHref,
  onEnter,
  onMove,
  onLeave,
}: {
  day: WorkDay;
  mode: CostMode;
  sessionHref: (route: { page: "session"; sessionId: number }) => string;
  onEnter: (event: MouseEvent, item: LaneSegment) => void;
  onMove: (event: MouseEvent) => void;
  onLeave: () => void;
}) {
  const { m, locale } = useI18n();
  const t = m.timeline;
  const layout = useMemo(
    () => layoutSegments(day.segments, dayStartIso(day.day)),
    [day.segments, day.day],
  );
  const lanes = useMemo(() => Math.max(1, laneCount(layout)), [layout]);
  const cost = costOf({ unified_cost: day.unified_cost, cost_snapshot: day.cost_snapshot }, mode);

  const [, month = "", dom = ""] = day.day.split("-");
  const empty = day.segment_count === 0;

  return (
    <section className={cn(panelClass, "overflow-hidden")}>
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-3">
        <div className="flex items-center gap-2.5">
          <div className="grid size-10 shrink-0 place-items-center rounded-lg border border-primary/15 bg-accent leading-none">
            <div className="text-center">
              <div className="text-[10px] text-muted-foreground">{t.month(Number(month))}</div>
              <div className="mt-0.5 text-base font-semibold tabular-nums text-accent-foreground">
                {Number(dom)}
              </div>
            </div>
          </div>
          <h2 className="text-sm font-semibold">
            {day.day}
            <span className="ml-2 rounded-full bg-muted px-2 py-0.5 text-xs font-normal text-muted-foreground">
              {locale === "en" ? weekdayLabel(day.day, locale) : `周${weekdayLabel(day.day, locale)}`}
            </span>
          </h2>
        </div>
        <p
          className={cn(
            "flex items-center gap-3 text-xs tabular-nums",
            empty ? "text-muted-foreground/70" : "text-muted-foreground",
          )}
        >
          <span>{t.daySegments(day.segment_count)}</span>
          <span>{formatTokens(day.total_tokens)} token</span>
          <span className="font-semibold text-foreground">{formatCost(cost)}</span>
        </p>
      </div>
      <div className="px-4 pb-4 pt-2">
        <div className="relative mb-1 h-4 text-[10px] text-muted-foreground">
          {AXIS_HOURS.map((hour) => (
            <span
              key={hour}
              className={cn(
                "absolute tabular-nums",
                hour === 0 ? "" : hour === 24 ? "-translate-x-full" : "-translate-x-1/2",
              )}
              style={{ left: `${(hour / 24) * 100}%` }}
            >
              {String(hour).padStart(2, "0")}:00
            </span>
          ))}
        </div>
        <div
          className="relative overflow-hidden rounded-xl bg-muted/40"
          style={{ height: lanes * LANE_HEIGHT }}
        >
          {NIGHT_BANDS.map(([from, to]) => (
            <div
              key={from}
              aria-hidden="true"
              className="absolute top-0 bottom-0 bg-foreground/[0.035]"
              style={{ left: `${(from / 24) * 100}%`, width: `${((to - from) / 24) * 100}%` }}
            />
          ))}
          {AXIS_HOURS.slice(1, -1).map((hour) => (
            <div
              key={hour}
              className="absolute top-0 bottom-0 border-l border-dashed border-border"
              style={{ left: `${(hour / 24) * 100}%` }}
            />
          ))}
          {layout.map((item) => {
            const left = (item.startMinutes / 1440) * 100;
            const width = Math.max(0, ((item.endMinutes - item.startMinutes) / 1440) * 100);
            const label = item.segment.title || m.common.untitled;
            const tone = sliceColor(item.segment.source, 0);
            return (
              <a
                key={`${item.segment.id}:${item.segment.start}`}
                href={sessionHref({ page: "session", sessionId: item.segment.id })}
                className="absolute flex items-center overflow-hidden rounded-[6px] border border-l-[3px] px-2 text-xs font-medium text-foreground no-underline hover:z-10 hover:brightness-105 focus-visible:z-10 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                style={{
                  left: `${left}%`,
                  width: `${width}%`,
                  minWidth: 8,
                  top: item.lane * LANE_HEIGHT + 4,
                  height: LANE_HEIGHT - 8,
                  borderColor: `color-mix(in srgb, ${tone} 32%, transparent)`,
                  borderLeftColor: tone,
                  background: `color-mix(in srgb, ${tone} 16%, var(--card))`,
                }}
                onMouseEnter={(event) => onEnter(event, item)}
                onMouseMove={onMove}
                onMouseLeave={onLeave}
                aria-label={t.open(label)}
              >
                <span className="truncate">{label}</span>
              </a>
            );
          })}
        </div>
      </div>
    </section>
  );
});

function SegmentTooltip({
  segment,
  pos,
  mode,
}: {
  segment: WorkSegment;
  pos: { x: number; y: number };
  mode: CostMode;
}) {
  const { m, locale } = useI18n();
  const t = m.timeline;
  const flipX = pos.x + TOOLTIP_MARGIN + TOOLTIP_WIDTH > window.innerWidth;
  const flipY = pos.y + TOOLTIP_MARGIN + TOOLTIP_HEIGHT > window.innerHeight;
  const cost = costOf(
    { unified_cost: segment.unified_cost, cost_snapshot: segment.cost_snapshot },
    mode,
  );
  return (
    <div
      role="tooltip"
      className="glass pointer-events-none fixed z-50 rounded-xl bg-popover px-3.5 py-3 text-xs shadow-[0_16px_40px_-12px_var(--shadow-soft)]"
      style={{
        width: TOOLTIP_WIDTH,
        left: flipX ? pos.x - TOOLTIP_MARGIN - TOOLTIP_WIDTH : pos.x + TOOLTIP_MARGIN,
        top: flipY ? pos.y - TOOLTIP_MARGIN - TOOLTIP_HEIGHT : pos.y + TOOLTIP_MARGIN,
      }}
    >
      <div className="mb-2 flex items-start gap-2 font-semibold text-foreground">
        <span
          aria-hidden="true"
          className="mt-1 size-2.5 shrink-0 rounded-sm"
          style={{ background: sliceColor(segment.source, 0) }}
        />
        <span className="line-clamp-2">{segment.title || m.common.untitled}</span>
      </div>
      <dl className="grid grid-cols-[4.5rem_1fr] gap-x-2 gap-y-1 text-muted-foreground">
        <dt>{t.memberDt}</dt>
        <dd className="truncate text-foreground">{segment.account}</dd>
        <dt>{t.projectDt}</dt>
        <dd className="truncate text-foreground">{projectOf(segment, t.unassigned)}</dd>
        <dt>{t.sourceDt}</dt>
        <dd className="flex items-center gap-1.5 text-foreground">
          <SourceIcon source={segment.source} size={14} />
          {sourceLabel(segment.source)}
        </dd>
        <dt>{t.start}</dt>
        <dd className="text-foreground">{formatClock(segment.start)}</dd>
        <dt>{t.end}</dt>
        <dd className="text-foreground">{formatClock(segment.end)}</dd>
        <dt>{t.duration}</dt>
        <dd className="text-foreground">{formatDuration(segment.start, segment.end, locale)}</dd>
        <dt>Token</dt>
        <dd className="text-foreground">{formatTokens(segment.total_tokens)}</dd>
        <dt>{t.cost}</dt>
        <dd className="text-foreground">{formatCost(cost)}</dd>
      </dl>
    </div>
  );
}
