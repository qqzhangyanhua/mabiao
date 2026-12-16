import { cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { setActiveLocale } from "../../i18n/runtime";
import { extremeReportDto } from "../../lib/reportExtremeFixtures";
import { toWrappedViewModel } from "../../lib/wrappedCopy";
import type { ReportSemanticDto } from "../../types";
import { renderWrappedCardSvg, renderWrappedLongPosterSvg } from "./svg";
import { WrappedLongPoster } from "./WrappedLongPoster";

afterEach(() => {
  cleanup();
  setActiveLocale("zh-CN");
});

it("shares metric values and redacted labels across preview and SVG exports", () => {
  setActiveLocale("en");
  const dto = extremeReportDto();
  dto.totals.cost_sources.unpriced_records = 7;
  dto.totals.cache_read_tokens = 125;
  dto.wrapped.cards_manifest.push(
    { id: "cost_cache", enabled: true },
    { id: "response_speed", enabled: true },
  );
  dto.wrapped.metrics = {
    cost_leaders: [
      {
        kind: "project",
        name: { baseline: "private-app", privacy: "Project-01" },
        cost: 2,
      },
    ],
    response_speed: [
      {
        source: "claude",
        model: { baseline: "private-model", privacy: "Model-01" },
        ttft_ms: { median: 210, p95: 415, mean: 250, sample_count: 9 },
        tokens_per_second: { median: null, mean: null, p95: null, sample_count: 0 },
      },
    ],
  };
  const semantic: ReportSemanticDto = {
    period_key: "week:2026-08-10:2026-08-16",
    start_date: dto.start_date,
    end_date: dto.end_date,
    analyzer_version: 3,
    from_cache: false,
    coverage: {
      total_sessions: 15,
      ready_sessions: 11,
      sampled_sessions: 11,
      unready_sessions: 4,
      excluded_generated_sessions: 0,
      bodyless_sources: [],
      bodyless_source_count: 0,
      is_sampled: false,
      sample_cap: 3000,
      filter_summary: {
        total_user_turns: 0,
        kept_user_turns: 0,
        filtered_slash_commands: 0,
        filtered_template_turns: 0,
        filtered_mechanical_turns: 0,
      },
    },
    vocabulary: null,
    themes: null,
    debug_story: null,
    human_moments: null,
    distilled_fingerprint: "",
    distilled_pack: {
      period_key: "week:2026-08-10:2026-08-16",
      start_date: dto.start_date,
      end_date: dto.end_date,
      sampled_sessions: 11,
      top_terms: [],
      catchphrases: [],
      languages: [],
      prompt_style: null,
      themes: [],
      evolution_granularity: "none",
      evolution_buckets: [],
      debug_story: null,
      human_moments: [],
    },
    top_tools: [],
    tool_skill_usage: {
      split_date: "2026-08-13",
      sessions: [5, 6],
      tools: [{ item: "read", calls: [4, 9] }],
      skills: [{ item: { baseline: "private-skill", privacy: "Skill-01" }, calls: [0, 3] }],
    },
    cards_manifest: [{ id: "tool_skill_usage", enabled: true }],
  };
  const data = toWrappedViewModel(dto, { privacyMask: true }, semantic)!;
  const { rerender } = render(<WrappedLongPoster data={data} skinId="wrapped-midnight" />);
  const costs = screen.getByRole("table", { name: "Cost and cache breakdown" });
  expect(within(costs).getByRole("row", { name: "Unpriced records 7" })).toBeTruthy();
  expect(screen.queryByRole("table", { name: "Top costs by model and project" })).toBeNull();
  const speeds = screen.getByRole("table", { name: "Sources and models with timing samples" });
  expect(within(speeds).getByText(/P95 ≈415ms · n=9/)).toBeTruthy();
  const tools = screen.getByRole("table", { name: "Top tool categories" });
  expect(
    within(tools).getByRole("row", {
      name: /Read 4\s+0\.80 per session 9\s+1\.50 per session/,
    }),
  ).toBeTruthy();
  expect(screen.queryByRole("table", { name: "Top skills" })).toBeNull();
  expect(screen.queryByText(/private-skill/)).toBeNull();
  expect(screen.queryByText(/private-app/)).toBeNull();

  for (const id of ["cost_cache", "response_speed", "tool_skill_usage"] as const) {
    const svg = renderWrappedCardSvg(data, id, "wrapped-midnight", "16:9");
    expect(
      new DOMParser().parseFromString(svg, "image/svg+xml").querySelector("parsererror"),
    ).toBeNull();
    expect(svg).not.toMatch(/private-(app|model|skill)/);
  }
  const longSvg = renderWrappedLongPosterSvg(data, "wrapped-midnight");
  expect(longSvg).toContain("11 of 15 conversations");
  expect(longSvg).not.toContain("Top costs by model and project");
  expect(longSvg).not.toContain("Top skills");

  // 仅有 skills、无工具类别时自动省略该卡片，不渲染空表格
  const skillsOnlySemantic: ReportSemanticDto = {
    ...semantic,
    tool_skill_usage: {
      ...semantic.tool_skill_usage!,
      tools: [],
    },
  };
  const skillsOnlyVm = toWrappedViewModel(dto, { privacyMask: true }, skillsOnlySemantic)!;
  expect(skillsOnlyVm.metricCards.tool_skill_usage).toBeUndefined();
  expect(skillsOnlyVm.enabledCards).not.toContain("tool_skill_usage");

  const annual = toWrappedViewModel({ ...dto, period_kind: "year" }, { privacyMask: true }, semantic)!;
  expect(annual.enabledCards).not.toContain("cost_cache");
  expect(annual.enabledCards).not.toContain("tool_skill_usage");
  expect(annual.enabledCards).toContain("response_speed");
  rerender(<WrappedLongPoster data={annual} skinId="wrapped-midnight" />);
  expect(screen.queryByRole("table", { name: "Cost and cache breakdown" })).toBeNull();
  expect(screen.queryByRole("table", { name: "Top tool categories" })).toBeNull();
  expect(screen.getByRole("table", { name: "Sources and models with timing samples" })).toBeTruthy();
  const annualSvg = renderWrappedLongPosterSvg(annual, "wrapped-midnight");
  expect(annualSvg).not.toContain("Cost and Cache");
  expect(annualSvg).not.toContain("Top Tools");
  expect(annualSvg).toContain("Model Response Speed");
});
