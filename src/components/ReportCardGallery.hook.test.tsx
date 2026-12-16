import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { setActiveLocale } from "../i18n/runtime";
import { emptyReportTotals, weekDays } from "../lib/reportExtremeFixtures";
import { toWrappedViewModel } from "../lib/wrappedCopy";
import type { ReportDto } from "../types";
import { ReportCardGallery } from "./ReportCardGallery";

beforeAll(() => {
  if (typeof globalThis.ResizeObserver === "undefined") {
    globalThis.ResizeObserver = class {
      observe() {}
      unobserve() {}
      disconnect() {}
    };
  }
});

function sampleWrappedDto(includeLateNight = false): ReportDto {
  const days = weekDays({ "2026-08-12": 1_200_000 });
  return {
    period_kind: "week",
    offset: 0,
    is_in_progress: false,
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    has_data: true,
    totals: { ...emptyReportTotals, total_tokens: 1_200_000, session_count: 4, cost: 2.5 },
    days,
    sources: [{ name: "claude", pct: 100 }],
    models: ["claude-sonnet-5"],
    insights: [],
    cursor_account: {
      total_tokens: 500_000,
      event_count: 5,
      cost: 1.5,
      models: ["gpt-5"],
    },
    wrapped: {
      top_projects: [
        {
          name: "/proj/secret-mabiao",
          alias: "Project-01",
          total_tokens: 1_200_000,
          session_count: 4,
          share_pct: 100,
          cost: 2.5,
        },
      ],
      rhythm: {
        days: days.map((d) => ({
          date: d.date,
          total_tokens: d.total_tokens,
          session_count: d.total_tokens > 0 ? 4 : 0,
          top_source: d.total_tokens > 0 ? "claude" : null,
          level: d.total_tokens > 0 ? 4 : 0,
        })),
        months: [{ month: "2026-08", total_tokens: 1_200_000, active_days: 1 }],
        active_days: 1,
        total_days: 7,
        longest_streak: { days: 1, start_date: "2026-08-12", end_date: "2026-08-12" },
        peak_day: {
          date: "2026-08-12",
          total_tokens: 1_200_000,
          session_count: 4,
          top_source: "claude",
          level: 4,
        },
      },
      circadian: {
        weekday_hour_matrix: Array.from({ length: 7 }, (_, w) =>
          Array.from({ length: 24 }, (_, h) => (w === 2 && h === 15 ? 1_200_000 : 0)),
        ),
        hourly_tokens: Array.from({ length: 24 }, (_, h) => (h === 15 ? 1_200_000 : 0)),
        peak_start_hour: 14,
        peak_end_hour: 18,
        peak_window_tokens: 1_200_000,
        peak_window_pct: 100,
        quiet_start_hour: 3,
        quiet_end_hour: 6,
        quiet_window_tokens: 0,
        weekday_total_tokens: 1_200_000,
        weekend_total_tokens: 0,
        weekday_days: 5,
        weekend_days: 2,
        weekday_daily_avg: 240_000,
        weekend_daily_avg: 0,
        weekday_balance: "weekday_heavier",
        chronotype: "daylight_builder",
      },
      late_night: includeLateNight
        ? {
            latest_time: "03:42",
            latest_hour: 3,
            latest_minute: 42,
            calendar_date: "2026-08-12",
            logical_date: "2026-08-11",
            late_night_days: 3,
            late_night_tokens: 240_000,
            late_night_pct: 20,
            kind: "deep_grind",
            source: "claude",
            project: "/proj/secret-mabiao",
            project_alias: "Project-01",
          }
        : null,
      persona: {
        id: "focused_craftsman",
        traits: [
          { kind: "single_source_loyalty", source: "claude", pct: 100 },
          { kind: "project_focus", project_count: 1, top_project_pct: 100 },
          { kind: "peak_focus_window", start_hour: 14, end_hour: 18 },
        ],
        active_days: 1,
        total_days: 7,
        longest_streak_days: 1,
        chronotype: "daylight_builder",
        avg_tokens_per_session: 300_000,
        cache_hit_pct: null,
        source_count: 1,
        project_count: 1,
        night_pct: 10,
      },
      cards_manifest: [
        { id: "cover", enabled: true },
        { id: "overview", enabled: true },
        { id: "rhythm", enabled: true },
        { id: "circadian", enabled: true },
        { id: "late_night", enabled: includeLateNight },
        { id: "persona", enabled: true },
      ],
    },
  };
}

describe("ReportCardGallery", () => {
  afterEach(() => {
    cleanup();
    setActiveLocale("zh-CN");
  });

  it("renders only cards enabled in cards_manifest, applies selected aspect ratio, and triggers per-card copy/save with card DOM node", () => {
    const data = toWrappedViewModel(sampleWrappedDto(false));
    expect(data).not.toBeNull();
    const onAspectChange = vi.fn();
    const onShareCard = vi.fn();

    render(
      <ReportCardGallery
        data={data!}
        skinId="wrapped-midnight"
        aspect="9:16"
        disabled={false}
        activeAction={null}
        onAspectChange={onAspectChange}
        onShareCard={onShareCard}
      />,
    );

    const cards = [...document.querySelectorAll("[data-wrapped-card]")];
    expect(cards.map((node) => node.getAttribute("data-wrapped-card"))).toEqual([
      "cover",
      "overview",
      "rhythm",
      "circadian",
      "persona",
    ]);
    expect(cards.every((node) => node.getAttribute("data-wrapped-aspect") === "9:16")).toBe(true);
    expect(cards.every((node) => node.getAttribute("data-wrapped-skin") === "wrapped-midnight")).toBe(
      true,
    );

    // 切换 3:4 / 1:1 / 16:9 画幅
    fireEvent.click(screen.getByRole("radio", { name: "3:4 社媒" }));
    expect(onAspectChange).toHaveBeenCalledWith("3:4");
    fireEvent.click(screen.getByRole("radio", { name: "1:1 方图" }));
    expect(onAspectChange).toHaveBeenCalledWith("1:1");
    fireEvent.click(screen.getByRole("radio", { name: "16:9 横版" }));
    expect(onAspectChange).toHaveBeenCalledWith("16:9");

    // 独立单卡复制与另存 PNG 携带对应卡片节点
    fireEvent.click(screen.getByRole("button", { name: "复制「总览」PNG" }));
    expect(onShareCard).toHaveBeenCalledWith(
      "overview",
      document.querySelector('[data-wrapped-card="overview"]'),
      false,
    );

    fireEvent.click(screen.getByRole("button", { name: "另存「编程人格」PNG" }));
    expect(onShareCard).toHaveBeenCalledWith(
      "persona",
      document.querySelector('[data-wrapped-card="persona"]'),
      true,
    );
  });

  it("renders late_night when enabled, supports English locale, and applies privacy mask without leaking project names", () => {
    setActiveLocale("en");
    const data = toWrappedViewModel(sampleWrappedDto(true), { privacyMask: true });
    expect(data).not.toBeNull();

    render(
      <ReportCardGallery
        data={data!}
        skinId="wrapped-editorial"
        aspect="16:9"
        disabled={false}
        activeAction={null}
        onAspectChange={vi.fn()}
        onShareCard={vi.fn()}
      />,
    );

    const cards = [...document.querySelectorAll("[data-wrapped-card]")];
    expect(cards.map((node) => node.getAttribute("data-wrapped-card"))).toEqual([
      "cover",
      "overview",
      "rhythm",
      "circadian",
      "late_night",
      "persona",
    ]);
    expect(cards.every((node) => node.getAttribute("data-wrapped-aspect") === "16:9")).toBe(true);
    expect(screen.getByRole("radio", { name: "16:9 Wide" })).toBeTruthy();
    expect(screen.queryByText(/secret-mabiao/)).toBeNull();
    expect(screen.getAllByText("Project-01").length).toBeGreaterThanOrEqual(2);
  });

  it("triggers per-card SVG export callback and disables export buttons when busy", () => {
    const data = toWrappedViewModel(sampleWrappedDto(false))!;
    const onExportCardSvg = vi.fn();

    const { rerender } = render(
      <ReportCardGallery
        data={data}
        skinId="wrapped-midnight"
        aspect="1:1"
        disabled={false}
        activeAction={null}
        onAspectChange={vi.fn()}
        onShareCard={vi.fn()}
        onExportCardSvg={onExportCardSvg}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "导出「总览」SVG" }));
    expect(onExportCardSvg).toHaveBeenCalledWith("overview");

    rerender(
      <ReportCardGallery
        data={data}
        skinId="wrapped-midnight"
        aspect="1:1"
        disabled={true}
        activeAction={{ cardId: "overview", action: "svg" }}
        onAspectChange={vi.fn()}
        onShareCard={vi.fn()}
        onExportCardSvg={onExportCardSvg}
      />,
    );

    expect(screen.getByRole("button", { name: "导出「总览」SVG" }).hasAttribute("disabled")).toBe(
      true,
    );
  });
});
