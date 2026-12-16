import { describe, expect, it } from "vitest";
import type { WorkSegment } from "../types";
import {
  axisTicks,
  axisTickStep,
  clampViewport,
  DAY_MINUTES,
  dayStartIso,
  extractTimelineFacets,
  filterSegments,
  formatMinuteClock,
  FULL_DAY_VIEWPORT,
  groupProjectedSegments,
  laneCount,
  layoutSegments,
  MIN_SEGMENT_MINUTES,
  MIN_VIEWPORT_SPAN,
  minutesSinceDayStart,
  minVisibleMinutes,
  panViewport,
  projectSegments,
  segmentDisplayMode,
  segmentHighlightState,
  viewportFromDrag,
  zoomViewport,
} from "./workTimeline";

const DAY_START = "2026-08-15T00:00:00.000Z";

function seg(overrides: Partial<WorkSegment> = {}): WorkSegment {
  return {
    session_id: "s1",
    source: "codex",
    project: "/proj/a",
    model: "gpt-5.1-codex",
    start: "2026-08-15T01:00:00.000Z",
    end: "2026-08-15T02:00:00.000Z",
    total_tokens: 100,
    cost: null,
    unpriced: false,
    ...overrides,
  };
}

describe("minutesSinceDayStart", () => {
  it("computes minutes from an epoch difference", () => {
    expect(minutesSinceDayStart("2026-08-15T01:30:00.000Z", DAY_START)).toBe(90);
    expect(minutesSinceDayStart(DAY_START, DAY_START)).toBe(0);
  });

  it("clamps to [0, DAY_MINUTES]", () => {
    expect(minutesSinceDayStart("2026-08-14T23:00:00.000Z", DAY_START)).toBe(0);
    expect(minutesSinceDayStart("2026-08-16T05:00:00.000Z", DAY_START)).toBe(DAY_MINUTES);
  });

  it("returns 0 for unparsable input instead of throwing", () => {
    expect(minutesSinceDayStart("not-a-date", DAY_START)).toBe(0);
  });
});

describe("layoutSegments", () => {
  it("keeps non-overlapping segments on a single lane", () => {
    const segments = [
      seg({ session_id: "a", start: "2026-08-15T01:00:00.000Z", end: "2026-08-15T02:00:00.000Z" }),
      seg({ session_id: "b", start: "2026-08-15T02:00:00.000Z", end: "2026-08-15T03:00:00.000Z" }),
      seg({ session_id: "c", start: "2026-08-15T03:30:00.000Z", end: "2026-08-15T04:00:00.000Z" }),
    ];
    const layout = layoutSegments(segments, DAY_START);
    expect(layout.every((item) => item.lane === 0)).toBe(true);
    expect(laneCount(layout)).toBe(1);
  });

  it("stacks overlapping segments onto separate lanes", () => {
    const segments = [
      seg({ session_id: "a", start: "2026-08-15T01:00:00.000Z", end: "2026-08-15T03:00:00.000Z" }),
      seg({ session_id: "b", start: "2026-08-15T01:30:00.000Z", end: "2026-08-15T02:30:00.000Z" }),
    ];
    const layout = layoutSegments(segments, DAY_START);
    const byId = new Map(layout.map((item) => [item.segment.session_id, item.lane]));
    expect(byId.get("a")).toBe(0);
    expect(byId.get("b")).toBe(1);
    expect(laneCount(layout)).toBe(2);
  });

  it("assigns a distinct lane per session when three overlap at once", () => {
    const segments = [
      seg({ session_id: "a", start: "2026-08-15T01:00:00.000Z", end: "2026-08-15T04:00:00.000Z" }),
      seg({ session_id: "b", start: "2026-08-15T01:30:00.000Z", end: "2026-08-15T03:30:00.000Z" }),
      seg({ session_id: "c", start: "2026-08-15T02:00:00.000Z", end: "2026-08-15T03:00:00.000Z" }),
    ];
    const layout = layoutSegments(segments, DAY_START);
    expect(laneCount(layout)).toBe(3);
  });

  it("reuses a freed lane once its segment has ended", () => {
    const segments = [
      seg({ session_id: "a", start: "2026-08-15T01:00:00.000Z", end: "2026-08-15T02:00:00.000Z" }),
      seg({ session_id: "b", start: "2026-08-15T01:15:00.000Z", end: "2026-08-15T01:45:00.000Z" }),
      seg({ session_id: "c", start: "2026-08-15T02:30:00.000Z", end: "2026-08-15T03:00:00.000Z" }),
    ];
    const layout = layoutSegments(segments, DAY_START);
    const byId = new Map(layout.map((item) => [item.segment.session_id, item.lane]));
    expect(byId.get("a")).toBe(0);
    expect(byId.get("b")).toBe(1);
    // c starts after both a and b have ended, so it should reuse lane 0.
    expect(byId.get("c")).toBe(0);
    expect(laneCount(layout)).toBe(2);
  });

  it("gives zero-width segments a minimum visible width without mutating the source segment", () => {
    const zeroWidth = seg({
      session_id: "z",
      start: "2026-08-15T05:00:00.000Z",
      end: "2026-08-15T05:00:00.000Z",
    });
    const [placed] = layoutSegments([zeroWidth], DAY_START);
    expect(placed.endMinutes - placed.startMinutes).toBe(MIN_SEGMENT_MINUTES);
    expect(placed.segment).toBe(zeroWidth);
    expect(zeroWidth.start).toBe(zeroWidth.end);
  });

  it("is insensitive to input order", () => {
    const early = seg({
      session_id: "early",
      start: "2026-08-15T01:00:00.000Z",
      end: "2026-08-15T01:30:00.000Z",
    });
    const late = seg({
      session_id: "late",
      start: "2026-08-15T05:00:00.000Z",
      end: "2026-08-15T05:30:00.000Z",
    });
    const forward = layoutSegments([early, late], DAY_START);
    const backward = layoutSegments([late, early], DAY_START);
    const laneOf = (layout: typeof forward, id: string) =>
      layout.find((item) => item.segment.session_id === id)?.lane;
    expect(laneOf(forward, "early")).toBe(laneOf(backward, "early"));
    expect(laneOf(forward, "late")).toBe(laneOf(backward, "late"));
  });
});

describe("laneCount", () => {
  it("returns 0 for an empty layout", () => {
    expect(laneCount([])).toBe(0);
  });
});

describe("dayStartIso", () => {
  it("round-trips with minutesSinceDayStart to give a zero offset for the same day", () => {
    const start = dayStartIso("2026-08-15");
    expect(minutesSinceDayStart(start, start)).toBe(0);
    expect(Number.isNaN(Date.parse(start))).toBe(false);
  });
});

describe("viewport zoom and pan", () => {
  it("formats day minutes as HH:MM including 00:00 and 24:00", () => {
    expect(formatMinuteClock(0)).toBe("00:00");
    expect(formatMinuteClock(95)).toBe("01:35");
    expect(formatMinuteClock(720)).toBe("12:00");
    expect(formatMinuteClock(DAY_MINUTES)).toBe("24:00");
  });

  it("clamps viewport boundaries to [0, 1440] and enforces 60-minute minimum span", () => {
    expect(clampViewport(-120, 2000)).toEqual(FULL_DAY_VIEWPORT);
    expect(clampViewport(600, 300)).toEqual({ startMin: 300, endMin: 600 });
    expect(clampViewport(500, 520)).toEqual({ startMin: 480, endMin: 540 });
    expect(clampViewport(0, 15)).toEqual({ startMin: 0, endMin: MIN_VIEWPORT_SPAN });
    expect(clampViewport(1430, 1440)).toEqual({
      startMin: DAY_MINUTES - MIN_VIEWPORT_SPAN,
      endMin: DAY_MINUTES,
    });
  });

  it("zooms around center by default and preserves cursor anchor when specified", () => {
    // Full day [0, 1440] zoomed in 2x at center -> [360, 1080] (06:00 - 18:00)
    expect(zoomViewport(FULL_DAY_VIEWPORT, 0.5)).toEqual({ startMin: 360, endMin: 1080 });

    // Full day [0, 1440] zoomed in 2x anchored at 09:00 (540 min = 37.5% across)
    // Next span is 720, so 540 must stay at 37.5% -> start = 540 - 270 = 270, end = 990.
    const anchored = zoomViewport(FULL_DAY_VIEWPORT, 0.5, 540);
    expect(anchored).toEqual({ startMin: 270, endMin: 990 });
    expect((540 - anchored.startMin) / (anchored.endMin - anchored.startMin)).toBeCloseTo(
      540 / DAY_MINUTES,
      5,
    );

    // Cannot zoom narrower than 60 minutes.
    expect(zoomViewport({ startMin: 500, endMin: 580 }, 0.25)).toEqual({
      startMin: 510,
      endMin: 570,
    });

    // Zooming out past full day clamps back to [0, 1440].
    expect(zoomViewport({ startMin: 360, endMin: 1080 }, 4)).toEqual(FULL_DAY_VIEWPORT);
  });

  it("pans within [0, 1440] without distorting the visible span", () => {
    const vp = { startMin: 480, endMin: 720 }; // 4h span
    expect(panViewport(vp, 60)).toEqual({ startMin: 540, endMin: 780 });
    expect(panViewport(vp, -600)).toEqual({ startMin: 0, endMin: 240 });
    expect(panViewport(vp, 2000)).toEqual({ startMin: 1200, endMin: 1440 });
  });

  it("maps ruler drag ratios onto the current viewport in either direction", () => {
    // Dragging 25%..75% on full day -> [360, 1080]
    expect(viewportFromDrag(0.25, 0.75, FULL_DAY_VIEWPORT)).toEqual({
      startMin: 360,
      endMin: 1080,
    });
    // Right-to-left drag on [360, 1080] from 0.5 to 0.25 -> [540, 720]
    expect(viewportFromDrag(0.5, 0.25, { startMin: 360, endMin: 1080 })).toEqual({
      startMin: 540,
      endMin: 720,
    });
    // Narrow drag below 60 minutes expands to minimum span within [0, 1440]
    const narrow = viewportFromDrag(0.5, 0.51, FULL_DAY_VIEWPORT);
    expect(narrow.endMin - narrow.startMin).toBe(MIN_VIEWPORT_SPAN);
  });
});

describe("adaptive axis ticks", () => {
  it("switches tick interval across 3h / 1h / 30m / 15m based on visible span", () => {
    expect(axisTickStep(1440)).toBe(180);
    expect(axisTickStep(721)).toBe(180);
    expect(axisTickStep(720)).toBe(60);
    expect(axisTickStep(241)).toBe(60);
    expect(axisTickStep(240)).toBe(30);
    expect(axisTickStep(121)).toBe(30);
    expect(axisTickStep(120)).toBe(15);
    expect(axisTickStep(60)).toBe(15);
  });

  it("produces aligned ticks with percentage positions within the visible window", () => {
    const fullDay = axisTicks(FULL_DAY_VIEWPORT);
    expect(fullDay.map((t) => t.label)).toEqual([
      "00:00",
      "03:00",
      "06:00",
      "09:00",
      "12:00",
      "15:00",
      "18:00",
      "21:00",
      "24:00",
    ]);
    expect(fullDay[0]?.leftPct).toBe(0);
    expect(fullDay[4]?.leftPct).toBe(50);
    expect(fullDay[8]?.leftPct).toBe(100);

    // 1-hour window [09:00, 10:00] -> 15m ticks
    const oneHour = axisTicks({ startMin: 540, endMin: 600 });
    expect(oneHour.map((t) => t.label)).toEqual(["09:00", "09:15", "09:30", "09:45", "10:00"]);
    expect(oneHour[2]?.leftPct).toBe(50);

    // Unaligned 90-minute window [09:10, 10:40] -> 15m ticks starting at 09:15
    const unaligned = axisTicks({ startMin: 550, endMin: 640 });
    expect(unaligned.map((t) => t.label)).toEqual([
      "09:15",
      "09:30",
      "09:45",
      "10:00",
      "10:15",
      "10:30",
    ]);
    expect(unaligned[0]?.leftPct).toBeCloseTo((5 / 90) * 100, 5);
  });
});

describe("viewport projection and segment display mode", () => {
  it("scales minimum visible segment minutes proportionally with visible window span", () => {
    expect(minVisibleMinutes(1440)).toBe(MIN_SEGMENT_MINUTES);
    expect(minVisibleMinutes(720)).toBe(3);
    expect(minVisibleMinutes(240)).toBe(1);
    expect(minVisibleMinutes(60)).toBe(0.25);
  });

  it("uses scaled minimum duration when laying out zoomed views without stretching true short spans", () => {
    // 2-minute session from 09:00 to 09:02
    const shortSeg = seg({
      session_id: "short",
      start: "2026-08-15T09:00:00.000Z",
      end: "2026-08-15T09:02:00.000Z",
    });
    const [fullDayItem] = layoutSegments([shortSeg], DAY_START, minVisibleMinutes(1440));
    expect(fullDayItem.endMinutes - fullDayItem.startMinutes).toBe(6);

    // At 4h zoom (minVisibleMinutes = 1), 2-minute session keeps its true 2-minute duration.
    const [zoomedItem] = layoutSegments([shortSeg], DAY_START, minVisibleMinutes(240));
    expect(zoomedItem.endMinutes - zoomedItem.startMinutes).toBe(2);
  });

  it("clips segments to viewport, skips out-of-window segments, and preserves clickable min width inside bounds", () => {
    const segments = [
      // Completely before [09:00, 12:00]
      seg({
        session_id: "before",
        start: "2026-08-15T06:00:00.000Z",
        end: "2026-08-15T08:00:00.000Z",
      }),
      // Partially overlapping left edge (08:30 - 09:30 -> clipped to 09:00 - 09:30)
      seg({
        session_id: "left-clip",
        start: "2026-08-15T08:30:00.000Z",
        end: "2026-08-15T09:30:00.000Z",
      }),
      // Short 1-minute segment near right edge (11:59 - 12:00)
      seg({
        session_id: "right-edge-short",
        start: "2026-08-15T11:59:00.000Z",
        end: "2026-08-15T12:00:00.000Z",
      }),
      // Completely after [09:00, 12:00]
      seg({
        session_id: "after",
        start: "2026-08-15T13:00:00.000Z",
        end: "2026-08-15T14:00:00.000Z",
      }),
    ];
    const vp = { startMin: 540, endMin: 720 }; // 09:00 - 12:00 (180 min)
    const layout = layoutSegments(segments, DAY_START, minVisibleMinutes(180));
    const projected = projectSegments(layout, vp, 960);

    expect(projected.map((p) => p.item.segment.session_id)).toEqual([
      "left-clip",
      "right-edge-short",
    ]);

    const leftClip = projected[0];
    expect(leftClip.clippedLeft).toBe(true);
    expect(leftClip.clippedRight).toBe(false);
    expect(leftClip.leftPct).toBeCloseTo(0, 5);
    // 30 / 180 = 16.6667% -> 160px on 960px container -> full mode
    expect(leftClip.widthPct).toBeCloseTo((30 / 180) * 100, 5);
    expect(leftClip.displayMode).toBe("full");

    const rightEdge = projected[1];
    expect(rightEdge.displayMode).toBe("icon");
    // Guaranteed clickable width (>= 24px on 960px = 2.5%) and never overflows 100%
    expect(rightEdge.widthPct).toBeCloseTo(2.5, 5);
    expect(rightEdge.leftPct + rightEdge.widthPct).toBeLessThanOrEqual(100.0001);
  });

  it("packs visible bars by clickable width, including short bars shifted in from the right edge", () => {
    const segments = [
      seg({ session_id: "earlier", start: "2026-08-15T01:00:00Z", end: "2026-08-15T02:00:00Z" }),
      seg({
        session_id: "earlier-overlap",
        start: "2026-08-15T01:00:00Z",
        end: "2026-08-15T02:00:00Z",
      }),
      seg({ session_id: "visible", start: "2026-08-15T11:51:00Z", end: "2026-08-15T11:53:00Z" }),
      seg({ session_id: "right-edge", start: "2026-08-15T11:59:00Z", end: "2026-08-15T12:00:00Z" }),
    ];
    const viewport = { startMin: 600, endMin: 720 };
    const layout = layoutSegments(segments, DAY_START, minVisibleMinutes(120));
    expect(layout.slice(2).map(({ lane }) => lane)).toEqual([0, 0]);

    const projected = projectSegments(layout, viewport, 320);
    expect(projected.map(({ item }) => [item.segment.session_id, item.lane])).toEqual([
      ["visible", 0],
      ["right-edge", 1],
    ]);
  });

  it("degrades narrow segments to icon-only, medium to compact, and wide to full", () => {
    // On a 960px container:
    // 20% = 192px -> full
    expect(segmentDisplayMode(20, 960)).toBe("full");
    // 10% = 96px -> compact (icon + project short name)
    expect(segmentDisplayMode(10, 960)).toBe("compact");
    // 4% = 38.4px -> icon-only (no truncated text)
    expect(segmentDisplayMode(4, 960)).toBe("icon");
    // 1% = 9.6px -> icon-only
    expect(segmentDisplayMode(1, 960)).toBe("icon");
  });
});

describe("source/project facets, filtering, and hover highlight", () => {
  const sample = [
    seg({
      session_id: "c1",
      source: "claude",
      project: "/proj/alpha",
      start: "2026-08-15T09:00:00.000Z",
      end: "2026-08-15T11:00:00.000Z",
    }),
    seg({
      session_id: "x1",
      source: "codex",
      project: "/proj/alpha",
      start: "2026-08-15T09:30:00.000Z",
      end: "2026-08-15T10:30:00.000Z",
    }),
    seg({
      session_id: "x2",
      source: "codex",
      project: "/proj/beta",
      start: "2026-08-15T09:45:00.000Z",
      end: "2026-08-15T10:15:00.000Z",
    }),
    seg({
      session_id: "g1",
      source: "gemini",
      project: "/proj/beta",
      start: "2026-08-15T14:00:00.000Z",
      end: "2026-08-15T15:00:00.000Z",
    }),
  ];

  it("extracts distinct source and project facets sorted by frequency then value", () => {
    const facets = extractTimelineFacets(sample);
    expect(facets.sources).toEqual([
      { value: "codex", count: 2 },
      { value: "claude", count: 1 },
      { value: "gemini", count: 1 },
    ]);
    expect(facets.projects).toEqual([
      { value: "/proj/alpha", count: 2 },
      { value: "/proj/beta", count: 2 },
    ]);
  });

  it("filters segments by source/project and recompacts lanes without mutating input", () => {
    // Full day has 3 overlapping segments between 09:00 and 11:00 -> 3 lanes
    expect(laneCount(layoutSegments(sample, DAY_START))).toBe(3);

    const onlyClaude = filterSegments(sample, { source: "claude", project: null });
    expect(onlyClaude.map((s) => s.session_id)).toEqual(["c1"]);
    expect(laneCount(layoutSegments(onlyClaude, DAY_START))).toBe(1);

    const codexBeta = filterSegments(sample, { source: "codex", project: "/proj/beta" });
    expect(codexBeta.map((s) => s.session_id)).toEqual(["x2"]);
    expect(sample).toHaveLength(4);
  });

  it("computes hover highlight states for source chips, project chips, and hovered segments", () => {
    const [c1, x1, x2, g1] = sample;

    expect(segmentHighlightState(c1, null)).toBe("normal");

    // Hovering source chip "codex"
    expect(segmentHighlightState(c1, { kind: "source", value: "codex" })).toBe("dimmed");
    expect(segmentHighlightState(x1, { kind: "source", value: "codex" })).toBe("highlighted");
    expect(segmentHighlightState(x2, { kind: "source", value: "codex" })).toBe("highlighted");

    // Hovering project chip "/proj/alpha"
    expect(segmentHighlightState(c1, { kind: "project", value: "/proj/alpha" })).toBe(
      "highlighted",
    );
    expect(segmentHighlightState(x1, { kind: "project", value: "/proj/alpha" })).toBe(
      "highlighted",
    );
    expect(segmentHighlightState(g1, { kind: "project", value: "/proj/alpha" })).toBe("dimmed");

    // Hovering segment c1 (claude, /proj/alpha): highlights same source OR same project, dims unrelated
    const segHover = { kind: "segment" as const, source: "claude", project: "/proj/alpha" };
    expect(segmentHighlightState(c1, segHover)).toBe("highlighted");
    expect(segmentHighlightState(x1, segHover)).toBe("highlighted"); // same project
    expect(segmentHighlightState(g1, segHover)).toBe("dimmed"); // neither

    // When already filtered by source = codex, hovering x1 (codex, /proj/alpha) highlights same project and dims /proj/beta
    const codexFilter = { source: "codex", project: null };
    const x1Hover = { kind: "segment" as const, source: "codex", project: "/proj/alpha" };
    expect(segmentHighlightState(x1, x1Hover, codexFilter)).toBe("highlighted");
    expect(segmentHighlightState(x2, x1Hover, codexFilter)).toBe("dimmed");
  });

  it("groups projected segments into project or source swimlanes ordered by token volume", () => {
    const weighted = [
      seg({
        session_id: "a1",
        source: "claude",
        project: "/proj/alpha",
        start: "2026-08-15T09:00:00.000Z",
        end: "2026-08-15T11:00:00.000Z",
        total_tokens: 1_000,
      }),
      seg({
        session_id: "b1",
        source: "codex",
        project: "/proj/beta",
        start: "2026-08-15T09:30:00.000Z",
        end: "2026-08-15T10:30:00.000Z",
        total_tokens: 5_000,
      }),
      seg({
        session_id: "b2",
        source: "codex",
        project: "/proj/beta",
        start: "2026-08-15T09:45:00.000Z",
        end: "2026-08-15T10:15:00.000Z",
        total_tokens: 3_000,
      }),
    ];
    const projected = projectSegments(layoutSegments(weighted, DAY_START), FULL_DAY_VIEWPORT, 960);
    const byProject = groupProjectedSegments(projected, "project");
    expect(byProject.totalLanes).toBe(3);
    expect(byProject.groups.map((g) => [g.key, g.startLane, g.laneCount])).toEqual([
      ["/proj/beta", 0, 2],
      ["/proj/alpha", 2, 1],
    ]);

    const bySource = groupProjectedSegments(projected, "source");
    expect(bySource.totalLanes).toBe(3);
    expect(bySource.groups.map((g) => g.key)).toEqual(["codex", "claude"]);
  });
});
