import { describe, expect, it } from "vitest";
import {
  buildTimelineRows,
  pruneTimelineMeasurements,
  TIMELINE_OVERSCAN,
  TIMELINE_ROW_ESTIMATE,
  timelineAnchorAtOffset,
  timelineEventRowIndex,
  timelineHighlightIndex,
  timelineOffsetAt,
  timelineScrollCorrection,
  timelineScrollTopForAnchor,
  timelineViewKind,
  timelineVisibleRange,
  timelineVisibleSequence,
} from "./conversationTimelineVirtual";
import type { ConversationAgentLink, ConversationEvent } from "../types";

const keysOf = (count: number) => Array.from({ length: count }, (_, index) => `e${index}`);

describe("timelineVisibleRange", () => {
  it("空列表不挂行", () => {
    expect(
      timelineVisibleRange({
        scrollTop: 0,
        viewportHeight: 640,
        keys: [],
        measured: new Map(),
      }),
    ).toEqual({ start: 0, end: 0, paddingTop: 0, paddingBottom: 0, totalHeight: 0 });
  });

  it("内容不足一屏时全部挂上", () => {
    const keys = keysOf(4);
    const range = timelineVisibleRange({
      scrollTop: 0,
      viewportHeight: 640,
      keys,
      measured: new Map(),
    });
    expect(range.start).toBe(0);
    expect(range.end).toBe(4);
    expect(range.paddingTop).toBe(0);
    expect(range.paddingBottom).toBe(0);
    expect(range.totalHeight).toBe(4 * TIMELINE_ROW_ESTIMATE);
  });

  it("1000 条时中间视口大约挂 30–50 行", () => {
    const keys = keysOf(1000);
    const range = timelineVisibleRange({
      scrollTop: 48_000,
      viewportHeight: 640,
      keys,
      measured: new Map(),
    });
    const mounted = range.end - range.start;
    expect(mounted).toBeGreaterThanOrEqual(30);
    expect(mounted).toBeLessThanOrEqual(50);
    expect(range.paddingTop + range.paddingBottom + mounted * TIMELINE_ROW_ESTIMATE).toBe(
      range.totalHeight,
    );
    expect(range.totalHeight).toBe(1000 * TIMELINE_ROW_ESTIMATE);
  });

  it("贴底时只挂末尾窗口，不把开头 200 条画进 DOM", () => {
    const keys = keysOf(1000);
    const range = timelineVisibleRange({
      scrollTop: 0,
      viewportHeight: 640,
      keys,
      measured: new Map(),
      preferEnd: true,
    });
    expect(range.end).toBe(1000);
    expect(range.start).toBeGreaterThan(900);
    expect(range.end - range.start).toBeLessThanOrEqual(TIMELINE_OVERSCAN * 2 + 20);
  });

  it("已测量高度参与起止计算", () => {
    const keys = keysOf(10);
    const measured = new Map([
      ["e0", 400],
      ["e1", 400],
      ["e2", 400],
    ]);
    const range = timelineVisibleRange({
      scrollTop: 500,
      viewportHeight: 500,
      keys,
      measured,
      overscan: 0,
      estimate: 100,
    });
    expect(range.start).toBe(1);
    expect(range.end).toBe(3);
    expect(range.paddingTop).toBe(400);
  });
});

describe("timelineAnchorAtOffset / timelineScrollTopForAnchor", () => {
  it("记录第一条未完全滚出视口的行，prepend 后按新偏移还原", () => {
    const before = keysOf(3);
    const measured = new Map<string, number>();
    const anchor = timelineAnchorAtOffset(before, 150, measured, 100);
    expect(anchor).toEqual({ key: "e1", offset: -50 });

    const after = ["p0", "p1", "p2", ...before];
    expect(timelineScrollTopForAnchor(anchor!, after, measured, 100)).toBe(450);
  });

  it("跳过闸门行，锚定到事件行", () => {
    const keys = ["gate:before", "event:a", "event:b"];
    const eligible = new Set(["event:a", "event:b"]);
    expect(timelineAnchorAtOffset(keys, 0, new Map(), 80, eligible)).toEqual({
      key: "event:a",
      offset: 80,
    });
  });
});

describe("timelineScrollCorrection", () => {
  it("视口上方的行变高时把 scrollTop 一起推下去", () => {
    expect(
      timelineScrollCorrection({
        itemOffset: 0,
        previousHeight: 96,
        nextHeight: 180,
        scrollTop: 200,
      }),
    ).toBe(84);
  });

  it("视口内或下方的行变高不改 scrollTop", () => {
    expect(
      timelineScrollCorrection({
        itemOffset: 180,
        previousHeight: 96,
        nextHeight: 180,
        scrollTop: 200,
      }),
    ).toBe(0);
  });
});

describe("pruneTimelineMeasurements", () => {
  it("丢掉已经不在窗口里的行高", () => {
    const measured = new Map([
      ["a", 10],
      ["b", 20],
      ["c", 30],
    ]);
    pruneTimelineMeasurements(measured, ["b"]);
    expect([...measured.keys()]).toEqual(["b"]);
  });
});

describe("timelineOffsetAt", () => {
  it("按测量值累加，缺测用估计", () => {
    const keys = keysOf(3);
    const measured = new Map([["e1", 40]]);
    expect(timelineOffsetAt(keys, 2, measured, 10)).toBe(50);
    expect(timelineOffsetAt(keys, 99, measured, 10)).toBe(60);
  });
});

function event(id: string, kind: ConversationEvent["kind"] = "message"): ConversationEvent {
  return {
    event_id: id,
    sequence: 0,
    source_file: "session.jsonl",
    source_sequence: 0,
    kind,
    occurred_at: null,
    actor: null,
    name: null,
    text: null,
    details: {},
    attachments: [],
    capability_status: kind === "unadapted" ? "unadapted" : "complete",
    content_status: "complete",
  };
}

function link(id: string, launchEventId: string | null = null): ConversationAgentLink {
  return {
    relationship_id: id,
    session_id: id,
    launch_event_id: launchEventId,
    status: "linked",
    session: null,
  };
}

describe("buildTimelineRows", () => {
  it("闸门、错误、未适配折叠和未挂上的子代理各占一行", () => {
    const rows = buildTimelineRows({
      events: [event("m1"), event("u1", "unadapted")],
      hasMoreBefore: true,
      hasMoreAfter: true,
      error: "读取失败",
      agentLinks: [link("child-open", "m1"), link("child-trailing", null)],
    });
    expect(rows.map((row) => row.key)).toEqual([
      "gate:before",
      "error",
      "chat:m1",
      "unadapted",
      "gate:after",
      "trailing",
    ]);
    const trailing = rows.find((row) => row.type === "trailing");
    expect(trailing?.type === "trailing" ? trailing.links.map((item) => item.relationship_id) : []).toEqual([
      "child-trailing",
    ]);
  });

  it("把本轮引入标记插在对应事件前面，不重复铺首轮清单", () => {
    const rows = buildTimelineRows({
      events: [event("m1"), event("t1", "tool_call")],
      hasMoreBefore: false,
      hasMoreAfter: false,
      error: null,
      agentLinks: [],
      firstUses: [
        {
          event_id: "t1",
          sequence: 1,
          item_id: "docs",
          item_kind: "mcp_server",
          item_layer: "injected",
          label: "search_docs",
        },
      ],
    });
    expect(rows.map((row) => row.key)).toEqual([
      "chat:m1",
      "first-use:t1:mcp_server:docs:search_docs",
      "chat:t1",
    ]);
  });
});

describe("timelineHighlightIndex", () => {
  it("命中对话轮次里的事件，否则回落到未适配组", () => {
    const rows = buildTimelineRows({
      events: [event("m1"), event("u1", "unadapted")],
      hasMoreBefore: true,
      hasMoreAfter: false,
      error: null,
      agentLinks: [],
    });
    expect(timelineHighlightIndex(rows, "m1")).toBe(1);
    expect(timelineHighlightIndex(rows, "missing")).toBe(2);
    expect(timelineHighlightIndex(rows, null)).toBe(-1);
  });
});

describe("timelineEventRowIndex & timelineVisibleSequence", () => {
  it("精确查找事件行，不把缺失事件回落到未适配组", () => {
    const rows = buildTimelineRows({
      events: [event("m1"), event("u1", "unadapted")],
      hasMoreBefore: true,
      hasMoreAfter: false,
      error: null,
      agentLinks: [],
    });
    expect(timelineEventRowIndex(rows, "m1")).toBe(1);
    expect(timelineEventRowIndex(rows, "u1")).toBe(2);
    expect(timelineEventRowIndex(rows, "missing")).toBe(-1);
    expect(timelineEventRowIndex(rows, null)).toBe(-1);
  });

  it("按探测偏移解析当前可见事件 sequence，跳过闸门并兼容 preferEnd", () => {
    const events: ConversationEvent[] = [
      { ...event("e10"), sequence: 10, actor: "user", text: "turn 1" },
      { ...event("e11"), sequence: 11, actor: "assistant", text: "reply 1" },
      { ...event("e20"), sequence: 20, actor: "user", text: "turn 2" },
    ];
    const rows = buildTimelineRows({
      events,
      hasMoreBefore: true,
      hasMoreAfter: false,
      error: null,
      agentLinks: [],
    });
    const keys = rows.map((row) => row.key);
    // rows: [gate:before (0..96), chat:e10 (96..192), chat:e11 (192..288), chat:e20 (288..384)]
    expect(
      timelineVisibleSequence({
        rows,
        keys,
        scrollTop: 0,
        viewportHeight: 0,
        measured: new Map(),
        events,
        preferEnd: true,
      }),
    ).toBe(20);
    expect(
      timelineVisibleSequence({
        rows,
        keys,
        scrollTop: 0,
        viewportHeight: 0,
        measured: new Map(),
        events,
        preferEnd: false,
      }),
    ).toBe(10);
    // 跳转到 chat:e20 时 scrollTop = 288 - 8 = 280，探测点 280 + 16 = 296 落在 chat:e20
    expect(
      timelineVisibleSequence({
        rows,
        keys,
        scrollTop: 280,
        viewportHeight: 0,
        measured: new Map(),
        events,
        preferEnd: false,
      }),
    ).toBe(20);
  });
});

describe("timelineViewKind", () => {
  it("空窗、加载和错误优先于行列表", () => {
    expect(
      timelineViewKind({
        loading: true,
        error: null,
        eventCount: 0,
        eventsLength: 0,
        agentLinkCount: 0,
      }),
    ).toBe("loading");
    expect(
      timelineViewKind({
        loading: false,
        error: "失败",
        eventCount: 0,
        eventsLength: 0,
        agentLinkCount: 0,
      }),
    ).toBe("error");
    expect(
      timelineViewKind({
        loading: false,
        error: null,
        eventCount: 0,
        eventsLength: 0,
        agentLinkCount: 0,
      }),
    ).toBe("empty");
    expect(
      timelineViewKind({
        loading: false,
        error: null,
        eventCount: 2,
        eventsLength: 2,
        agentLinkCount: 0,
      }),
    ).toBe("rows");
  });
});
