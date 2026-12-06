import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { WorkSegment, WorkTimelineDto } from "../types";
import { WorkTimeline } from "./WorkTimeline";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

function localIso(day: string, hour: number, minute = 0): string {
  const d = new Date(`${day}T00:00:00`);
  d.setMinutes(d.getMinutes() + hour * 60 + minute);
  return d.toISOString();
}

function makeSegment(day: string, overrides: Partial<WorkSegment> = {}): WorkSegment {
  return {
    session_id: "sess-1",
    source: "codex",
    project: "/workspace/mabiao",
    model: "gpt-5.1-codex",
    start: localIso(day, 9, 0),
    end: localIso(day, 12, 0),
    total_tokens: 12_000,
    cost: null,
    unpriced: false,
    ...overrides,
  };
}

function makeTimelineDto(day: string, segments: WorkSegment[]): WorkTimelineDto {
  return {
    day,
    total_tokens: 98_765,
    segment_count: segments.length,
    turn_count: 42,
    ai_exec_minutes: 135,
    active_minutes: 12,
    peak_parallel: 3,
    parallel_intensity: 1.8,
    segments,
  };
}

describe("WorkTimeline", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    window.location.hash = "";
  });

  afterEach(() => {
    cleanup();
  });

  it("supports toolbar zoom/pan, ruler drag selection, Ctrl+wheel zoom, adaptive ticks, and resets viewport on day change", async () => {
    const day1 = "2026-08-15";
    const day2 = "2026-08-16";
    const dtoDay1 = makeTimelineDto(day1, [
      makeSegment(day1, {
        session_id: "s-morning",
        start: localIso(day1, 9, 0),
        end: localIso(day1, 11, 0),
      }),
    ]);
    const dtoDay2 = makeTimelineDto(day2, [
      makeSegment(day2, {
        session_id: "s-next",
        start: localIso(day2, 14, 0),
        end: localIso(day2, 15, 0),
      }),
    ]);

    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "get_work_timeline") {
        const day = (args as { day?: string } | undefined)?.day;
        return Promise.resolve(day === day2 ? dtoDay2 : dtoDay1);
      }
      return Promise.resolve(null);
    });

    render(<WorkTimeline initialDay={day1} />);

    // Initial full-day window and 3h ruler ticks
    expect(await screen.findByText("00:00 – 24:00")).toBeTruthy();
    expect(screen.getByText("03:00")).toBeTruthy();
    expect(screen.queryByText("07:00")).toBeNull();

    // Zoom in via toolbar -> [06:00, 18:00] (12h span -> 1h ticks)
    fireEvent.click(screen.getByRole("button", { name: "放大" }));
    expect(screen.getByText("06:00 – 18:00")).toBeTruthy();
    expect(screen.getByText("07:00")).toBeTruthy();

    // Pan right via toolbar -> shifts window right keeping 12h span
    fireEvent.click(screen.getByRole("button", { name: "向右平移" }));
    expect(screen.getByText("09:00 – 21:00")).toBeTruthy();

    // Reset full day
    fireEvent.click(screen.getByRole("button", { name: "重置全天" }));
    expect(screen.getByText("00:00 – 24:00")).toBeTruthy();
    expect(screen.queryByText("07:00")).toBeNull();

    // Horizontal drag selection on ruler from 25% (250px) to 50% (500px) on a 1000px ruler -> [06:00, 12:00]
    const ruler = screen.getByLabelText("时间轴标尺");
    vi.spyOn(ruler, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      right: 1000,
      bottom: 24,
      width: 1000,
      height: 24,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    });
    fireEvent.mouseDown(ruler, { clientX: 250, button: 0 });
    fireEvent.mouseMove(window, { clientX: 500 });
    fireEvent.mouseUp(window, { clientX: 500 });
    expect(screen.getByText("06:00 – 12:00")).toBeTruthy();

    // Ctrl + wheel zoom in anchored at midpoint (09:00 = 500px) narrows window further
    const axisWrap = ruler.parentElement!;
    vi.spyOn(axisWrap, "getBoundingClientRect").mockReturnValue({
      left: 0,
      top: 0,
      right: 1000,
      bottom: 120,
      width: 1000,
      height: 120,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    });
    fireEvent.wheel(axisWrap, { ctrlKey: true, deltaY: -120, clientX: 500 });
    expect(screen.queryByText("06:00 – 12:00")).toBeNull();
    // After 0.75x zoom on 360m (270m) -> still 1h; zoom in twice more to cross <=240m (30m ticks)
    fireEvent.wheel(axisWrap, { ctrlKey: true, deltaY: -120, clientX: 500 });
    expect(screen.getByText("09:30")).toBeTruthy();

    // Switching day resets viewport back to full day 00:00 – 24:00
    fireEvent.click(screen.getByRole("button", { name: "后一天" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("get_work_timeline", { day: day2 });
    });
    expect(screen.getByText("00:00 – 24:00")).toBeTruthy();
  });

  it("renders narrow segments as centered brand icon only while preserving tooltip and click navigation", async () => {
    const day = "2026-08-15";
    const onSessionClick = vi.fn();
    // On default 960px container over 24h (1440m):
    // - 10 min -> 0.69% (boosted to 2.5% = 24px < 76px) -> icon-only
    // - 150 min -> 10.4% (100px, 76..159px) -> compact (project name only)
    // - 300 min -> 20.8% (200px >= 160px) -> full (project · source/model)
    const dto = makeTimelineDto(day, [
      makeSegment(day, {
        session_id: "narrow-sess",
        source: "claude",
        project: "/workspace/tiny-task",
        model: "claude-sonnet-4-5",
        start: localIso(day, 1, 0),
        end: localIso(day, 1, 10),
        total_tokens: 450,
        cost: 0.015,
        unpriced: true,
        ttft_ms: 450,
        tokens_per_second: 123,
      }),
      makeSegment(day, {
        session_id: "medium-sess",
        source: "codex",
        project: "/workspace/mid-repo",
        model: "gpt-5.1-codex",
        start: localIso(day, 5, 0),
        end: localIso(day, 7, 30),
        total_tokens: 5_000,
      }),
      makeSegment(day, {
        session_id: "wide-sess",
        source: "gemini",
        project: "/workspace/big-app",
        model: "gemini-2.5-pro",
        start: localIso(day, 12, 0),
        end: localIso(day, 17, 0),
        total_tokens: 20_000,
      }),
    ]);

    invokeMock.mockResolvedValue(dto);
    render(<WorkTimeline initialDay={day} onSessionClick={onSessionClick} />);

    const narrowBtn = await screen.findByRole("button", {
      name: /tiny-task · Claude Code\/claude-sonnet-4-5/,
    });
    const mediumBtn = screen.getByRole("button", {
      name: /mid-repo · Codex\/gpt-5\.1-codex/,
    });
    const wideBtn = screen.getByRole("button", {
      name: /big-app · Gemini CLI\/gemini-2\.5-pro/,
    });

    // Narrow segment renders brand icon only — zero text characters (no truncated "t...").
    expect(narrowBtn.textContent?.trim()).toBe("");
    expect(narrowBtn.querySelector(".source-ico")).toBeTruthy();

    // Medium segment renders brand icon + short project label without source/model suffix.
    expect(mediumBtn.textContent?.trim()).toBe("mid-repo");
    expect(mediumBtn.querySelector(".source-ico")).toBeTruthy();

    // Wide segment renders brand icon + full label.
    expect(wideBtn.textContent?.trim()).toBe("big-app · Gemini CLI/gemini-2.5-pro");
    expect(wideBtn.querySelector(".source-ico")).toBeTruthy();

    // Hovering narrow segment still shows full detail tooltip card.
    fireEvent.mouseEnter(narrowBtn, { clientX: 200, clientY: 160 });
    const tooltip = screen.getByRole("tooltip");
    expect(tooltip.textContent).toContain("tiny-task");
    expect(tooltip.textContent).toContain("Claude Code");
    expect(tooltip.textContent).toContain("claude-sonnet-4-5");
    expect(narrowBtn.getAttribute("aria-describedby")).toBe(tooltip.id);
    fireEvent.mouseMove(narrowBtn, { clientX: 210, clientY: 170 });
    expect(screen.getByRole("tooltip")).toBe(tooltip);
    expect(tooltip.textContent).toContain("450");
    expect(tooltip.textContent).toContain("费用（部分）");
    expect(tooltip.textContent).toContain("$0.02");
    expect(tooltip.textContent).toContain("平均首字≈450ms");
    expect(tooltip.textContent).toContain("平均速度≈123 tok/s");
    fireEvent.mouseLeave(narrowBtn);
    expect(screen.queryByRole("tooltip")).toBeNull();
    fireEvent.mouseEnter(mediumBtn);
    expect(screen.getByRole("tooltip").textContent).toContain("费用—平均首字—平均速度—");
    fireEvent.mouseLeave(mediumBtn);

    // Clicking narrow segment still navigates to conversation detail.
    fireEvent.click(narrowBtn);
    expect(onSessionClick).toHaveBeenCalledWith({ id: "narrow-sess", source: "claude" });
  });

  it("highlights matching segments on chip/segment hover, compacts lanes on chip filter, and keeps all 8 full-day KPIs invariant", async () => {
    const day = "2026-08-15";
    const dto = makeTimelineDto(day, [
      makeSegment(day, {
        session_id: "s1",
        source: "claude",
        project: "/workspace/alpha",
        model: "claude-sonnet-4-5",
        start: localIso(day, 9, 0),
        end: localIso(day, 12, 0),
        total_tokens: 40_000,
      }),
      makeSegment(day, {
        session_id: "s2",
        source: "codex",
        project: "/workspace/alpha",
        model: "gpt-5.1-codex",
        start: localIso(day, 9, 30),
        end: localIso(day, 11, 30),
        total_tokens: 30_000,
      }),
      makeSegment(day, {
        session_id: "s3",
        source: "codex",
        project: "/workspace/beta",
        model: "gpt-5.1-codex",
        start: localIso(day, 10, 0),
        end: localIso(day, 11, 0),
        total_tokens: 28_765,
      }),
    ]);

    invokeMock.mockResolvedValue(dto);
    const { container } = render(<WorkTimeline initialDay={day} />);

    const seg1 = await screen.findByRole("button", {
      name: /alpha · Claude Code\/claude-sonnet-4-5/,
    });
    const seg2 = screen.getByRole("button", {
      name: /alpha · Codex\/gpt-5\.1-codex/,
    });
    const seg3 = screen.getByRole("button", {
      name: /beta · Codex\/gpt-5\.1-codex/,
    });

    const readKpiValues = () =>
      Array.from(container.querySelectorAll(".worktime-kpis .kpi")).map((card) => ({
        label: card.querySelector(".kpi-label")?.textContent?.trim(),
        value: card.querySelector(".kpi-value")?.textContent?.trim(),
      }));

    const fullDayKpis = readKpiValues();
    expect(fullDayKpis).toHaveLength(8);
    expect(fullDayKpis.map((k) => k.label)).toEqual([
      "当日 Token 总消耗",
      "当日费用",
      "工作片段数",
      "对话轮次",
      "5 分钟活跃时长",
      "累计 AI 执行时长",
      "峰值并行",
      "并行强度",
    ]);
    expect(fullDayKpis[4]?.value).toBe("12m");
    expect(fullDayKpis[5]?.value).toBe("2h 15m");
    expect(screen.getByLabelText(/子代理会话已排除/)).toBeTruthy();
    expect(screen.getByLabelText(/多段同时进行会相加/)).toBeTruthy();
    expect(fullDayKpis[1]?.value).toBe("—");

    // 3 overlapping segments initially occupy 3 lanes (3 * 34px = 102px).
    const lanesEl = container.querySelector<HTMLElement>(".worktime-lanes");
    expect(lanesEl?.style.height).toBe("102px");

    // Hover source chip "Claude Code" -> seg1 highlighted, seg2 & seg3 dimmed.
    const claudeChip = screen.getByRole("button", { name: /^来源：Claude Code/ });
    fireEvent.mouseEnter(claudeChip);
    expect(seg1.classList.contains("is-highlighted")).toBe(true);
    expect(seg2.classList.contains("is-dimmed")).toBe(true);
    expect(seg3.classList.contains("is-dimmed")).toBe(true);
    fireEvent.mouseLeave(claudeChip);
    expect(seg1.classList.contains("is-highlighted")).toBe(false);
    expect(seg2.classList.contains("is-dimmed")).toBe(false);

    // Hover project chip "alpha" -> seg1 & seg2 highlighted, seg3 dimmed.
    const alphaChip = screen.getByRole("button", { name: /^项目：alpha/ });
    fireEvent.mouseEnter(alphaChip);
    expect(seg1.classList.contains("is-highlighted")).toBe(true);
    expect(seg2.classList.contains("is-highlighted")).toBe(true);
    expect(seg3.classList.contains("is-dimmed")).toBe(true);
    fireEvent.mouseLeave(alphaChip);

    // Hover lane segment seg1 (claude + alpha) -> seg1 & seg2 highlighted, seg3 dimmed.
    fireEvent.mouseEnter(seg1, { clientX: 100, clientY: 100 });
    expect(seg1.classList.contains("is-highlighted")).toBe(true);
    expect(seg2.classList.contains("is-highlighted")).toBe(true);
    expect(seg3.classList.contains("is-dimmed")).toBe(true);
    fireEvent.mouseLeave(seg1);

    // Click source chip "Claude Code" -> filters to 1/3, recompacts to 1 lane, preserves full-day KPIs.
    fireEvent.click(claudeChip);
    expect(screen.getByText("当前显示 1 / 3 个片段")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /alpha · Codex\/gpt-5\.1-codex/ })).toBeNull();
    expect(screen.queryByRole("button", { name: /beta · Codex\/gpt-5\.1-codex/ })).toBeNull();
    expect(lanesEl?.style.height).toBe("34px");
    expect(readKpiValues()).toEqual(fullDayKpis);

    // Combining with project "beta" yields 0/3 while keeping clear button & full-day KPIs intact.
    const betaChip = screen.getByRole("button", { name: /^项目：beta/ });
    fireEvent.click(betaChip);
    expect(screen.getByText("当前显示 0 / 3 个片段")).toBeTruthy();
    expect(readKpiValues()).toEqual(fullDayKpis);

    // One-click clear restores all 3 segments and hides filter count badge.
    fireEvent.click(screen.getAllByRole("button", { name: "清除筛选" })[0]);
    expect(screen.queryByText(/当前显示/)).toBeNull();
    expect(lanesEl?.style.height).toBe("102px");
    expect(screen.getByRole("button", { name: /beta · Codex\/gpt-5\.1-codex/ })).toBeTruthy();
    expect(readKpiValues()).toEqual(fullDayKpis);

    // Toggling the same chip twice activates and clears the filter.
    fireEvent.click(claudeChip);
    expect(claudeChip.getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByText("当前显示 1 / 3 个片段")).toBeTruthy();
    fireEvent.click(claudeChip);
    expect(claudeChip.getAttribute("aria-pressed")).toBe("false");
    expect(screen.queryByText(/当前显示/)).toBeNull();
  });

  it("keeps a selected project visible when collapsing the additional project filters", async () => {
    const day = "2026-08-15";
    const segments = ["alpha", "beta", "delta", "gamma", "omega", "zeta"].map((project) =>
      makeSegment(day, { session_id: project, project: `/workspace/${project}` }),
    );
    invokeMock.mockResolvedValue(makeTimelineDto(day, segments));

    render(<WorkTimeline initialDay={day} />);
    const more = await screen.findByRole("button", { name: "更多项目 (2)" });
    expect(screen.queryByRole("button", { name: /^项目：zeta/ })).toBeNull();

    fireEvent.click(more);
    expect(more.getAttribute("aria-expanded")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: /^项目：zeta/ }));
    fireEvent.click(more);

    expect(more.getAttribute("aria-expanded")).toBe("false");
    expect(screen.getByRole("button", { name: /^项目：zeta/ }).getAttribute("aria-pressed")).toBe(
      "true",
    );
    expect(screen.queryByRole("button", { name: /^项目：omega/ })).toBeNull();
    expect(screen.getByText("当前显示 1 / 6 个片段")).toBeTruthy();
  });

  it("ignores tiny accidental ruler clicks, supports Meta+wheel zoom and Shift+wheel pan, and clears active filter on day switch", async () => {
    const day1 = "2026-08-15";
    const day2 = "2026-08-16";
    const dtoDay1 = makeTimelineDto(day1, [
      makeSegment(day1, { session_id: "s1", source: "claude", project: "/workspace/a" }),
      makeSegment(day1, {
        session_id: "s2",
        source: "codex",
        project: "/workspace/b",
        start: localIso(day1, 14, 0),
        end: localIso(day1, 16, 0),
      }),
    ]);
    const dtoDay2 = makeTimelineDto(day2, [
      makeSegment(day2, { session_id: "s3", source: "codex", project: "/workspace/b" }),
    ]);

    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "get_work_timeline") {
        const day = (args as { day?: string } | undefined)?.day;
        return Promise.resolve(day === day2 ? dtoDay2 : dtoDay1);
      }
      return Promise.resolve(null);
    });

    render(<WorkTimeline initialDay={day1} />);
    expect(await screen.findByText("00:00 – 24:00")).toBeTruthy();

    const ruler = screen.getByLabelText("时间轴标尺");
    const rect = {
      left: 0,
      top: 0,
      right: 1000,
      bottom: 24,
      width: 1000,
      height: 24,
      x: 0,
      y: 0,
      toJSON: () => ({}),
    };
    vi.spyOn(ruler, "getBoundingClientRect").mockReturnValue(rect);
    const axisWrap = ruler.parentElement!;
    vi.spyOn(axisWrap, "getBoundingClientRect").mockReturnValue(rect);

    // Accidental 2px click on ruler must not zoom.
    fireEvent.mouseDown(ruler, { clientX: 400, button: 0 });
    fireEvent.mouseMove(window, { clientX: 402 });
    fireEvent.mouseUp(window, { clientX: 402 });
    expect(screen.getByText("00:00 – 24:00")).toBeTruthy();

    // Meta (⌘) + wheel zooms in, then Shift + wheel pans right, then 缩小 widens back.
    fireEvent.wheel(axisWrap, { metaKey: true, deltaY: -100, clientX: 500 });
    const afterZoom = screen.getByText(/^\d{2}:\d{2} – \d{2}:\d{2}$/).textContent;
    expect(afterZoom).not.toBe("00:00 – 24:00");

    fireEvent.wheel(axisWrap, { shiftKey: true, deltaY: 120, deltaX: 0 });
    expect(screen.getByText(/^\d{2}:\d{2} – \d{2}:\d{2}$/).textContent).not.toBe(afterZoom);

    fireEvent.click(screen.getByRole("button", { name: "缩小" }));
    expect(screen.getByText("00:00 – 24:00")).toBeTruthy();

    // Activate filter on day1, then switch to day2 -> filter resets cleanly so day2 segments show.
    fireEvent.click(screen.getByRole("button", { name: /^来源：Claude Code/ }));
    expect(screen.getByText("当前显示 1 / 2 个片段")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "后一天" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("get_work_timeline", { day: day2 });
    });
    expect(screen.queryByText(/当前显示/)).toBeNull();
    expect(screen.getByRole("button", { name: /b · Codex\/gpt-5\.1-codex/ })).toBeTruthy();
  });
});
