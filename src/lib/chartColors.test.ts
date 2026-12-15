import { describe, expect, it } from "vitest";
import {
  BRAND_BY_SLUG,
  BRAND_CHART_COLORS,
  BRAND_IDS,
  DEFAULT_BRAND_CHART_COLOR,
  OFFICIAL_QUOTA_PROVIDER_SLUGS,
  SOURCE_SLUGS,
} from "../generated/displayIdentity";
import {
  OPEN_DIMENSION_PALETTE,
  OTHER_CHART_COLOR,
  brandChartColor,
  openDimensionColor,
  sourceChartColor,
} from "./chartColors";
import {
  applicationStackedTrendOption,
  breakdownBarOption,
  modelSlices,
  providerTrendSeries,
} from "./chartTheme";
import type { ApplicationEfficiency, NamedAmount, ProviderRow } from "../types";

function named(name: string, total_tokens: number): NamedAmount {
  return {
    name,
    total_tokens,
    share: 0.25,
    cost: null,
    cache_savings_usd: null,
    unpriced: false,
    priced_tokens: total_tokens,
  };
}

function providerRow(provider: string, total_tokens: number): ProviderRow {
  return {
    provider,
    display_name: provider,
    channel: "official",
    call_count: 1,
    session_count: 1,
    model_count: 1,
    source_count: 1,
    input_tokens: total_tokens,
    output_tokens: 0,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    total_tokens,
    share: 0.25,
    cost: null,
    cache_savings_usd: null,
    unpriced: false,
    cache_hit_rate: null,
    ttft_ms: null,
    tokens_per_second: null,
    top_models: [],
    sources: ["claude"],
  };
}

function appRow(source: string, application: string, total_tokens: number): ApplicationEfficiency {
  return {
    source,
    application,
    metrics: {
      total_tokens,
      session_count: 1,
      cache_hit_rate: null,
      average_session_tokens: total_tokens,
      reasoning_share: null,
      cache_savings_usd: null,
      priced_tokens: total_tokens,
      cost: null,
      unpriced: false,
    },
  };
}

describe("chartColors", () => {
  it("maps every ADR 0028 source, official quota provider, and brand strictly to BRAND_CHART_COLORS", () => {
    for (const brand of BRAND_IDS) {
      expect(brandChartColor(brand)).toBe(BRAND_CHART_COLORS[brand]);
    }
    for (const slug of [...SOURCE_SLUGS, ...OFFICIAL_QUOTA_PROVIDER_SLUGS]) {
      const brand = BRAND_BY_SLUG[slug];
      const expected = brand ? BRAND_CHART_COLORS[brand] : DEFAULT_BRAND_CHART_COLOR;
      expect(sourceChartColor(slug)).toBe(expected);
    }
    expect(sourceChartColor("cursor")).toBe(BRAND_CHART_COLORS.cursor);
    expect(sourceChartColor("qoder_cn")).toBe(BRAND_CHART_COLORS.qoder);
    expect(sourceChartColor("devin")).toBe(DEFAULT_BRAND_CHART_COLOR);
    expect(sourceChartColor("nonexistent-source")).toBe(DEFAULT_BRAND_CHART_COLOR);
  });

  it("pins deterministic hex colors for open dimensions regardless of rank or filtering", () => {
    expect(OPEN_DIMENSION_PALETTE).not.toContain(OTHER_CHART_COLOR);

    for (const dim of ["model", "project", "provider", "tool_category"] as const) {
      const a = openDimensionColor(dim, "alpha-item");
      const b = openDimensionColor(dim, "alpha-item");
      expect(a).toBe(b);
      expect(a).toMatch(/^#[0-9a-f]{6}$/);
      expect(a).not.toBe(OTHER_CHART_COLOR);
    }

    expect(openDimensionColor("model", "")).toBe(OTHER_CHART_COLOR);
    expect(openDimensionColor("model", "（未标注）")).toBe(OTHER_CHART_COLOR);
    // CJK project paths hash deterministically and distinctly
    const zh1 = openDimensionColor("project", "/工作/码表");
    const zh2 = openDimensionColor("project", "/工作/码表");
    expect(zh1).toBe(zh2);
    expect(zh1).toMatch(/^#[0-9a-f]{6}$/);
  });

  it("keeps model donut colors stable when rank order swaps or items are filtered out", () => {
    const before = modelSlices([
      named("claude-sonnet-4", 500),
      named("gpt-5.2", 400),
      named("deepseek-v4", 300),
    ]);
    const swapped = modelSlices([
      named("gpt-5.2", 600),
      named("deepseek-v4", 450),
      named("claude-sonnet-4", 300),
    ]);
    const filtered = modelSlices([named("deepseek-v4", 300)]);

    const colorOf = (items: readonly { name: string; color: string }[], name: string) =>
      items.find((item) => item.name === name)?.color;

    expect(colorOf(before, "claude-sonnet-4")).toBe(colorOf(swapped, "claude-sonnet-4"));
    expect(colorOf(before, "gpt-5.2")).toBe(colorOf(swapped, "gpt-5.2"));
    expect(colorOf(before, "deepseek-v4")).toBe(colorOf(swapped, "deepseek-v4"));
    expect(colorOf(before, "deepseek-v4")).toBe(colorOf(filtered, "deepseek-v4"));
  });

  it("keeps provider trend colors stable across ranking shifts", () => {
    const first = providerTrendSeries([
      providerRow("anthropic", 500),
      providerRow("openrouter", 400),
      providerRow("openai", 300),
    ]);
    const reordered = providerTrendSeries([
      providerRow("openai", 700),
      providerRow("anthropic", 300),
    ]);

    expect(first.find((item) => item.key === "anthropic")?.color).toBe(
      reordered.find((item) => item.key === "anthropic")?.color,
    );
    expect(first.find((item) => item.key === "openai")?.color).toBe(
      reordered.find((item) => item.key === "openai")?.color,
    );
  });

  it("uses ADR 0028 BRAND_CHART_COLORS for application stacked trend even when rank changes", () => {
    const a = applicationStackedTrendOption(
      [{ bucket: "2026-08-01", total_tokens: 100, values: { claude: 60, codex: 40 } }],
      [appRow("claude", "Claude Code", 60), appRow("codex", "Codex", 40)],
    );
    const b = applicationStackedTrendOption(
      [{ bucket: "2026-08-01", total_tokens: 100, values: { claude: 40, codex: 60 } }],
      [appRow("codex", "Codex", 60), appRow("claude", "Claude Code", 40)],
    );
    const colorByName = (option: ReturnType<typeof applicationStackedTrendOption>) => {
      const series = (Array.isArray(option.series) ? option.series : []) as Array<{
        name?: string;
        itemStyle?: { color?: string };
      }>;
      return new Map(series.map((s) => [s.name, s.itemStyle?.color]));
    };
    expect(colorByName(a).get("Claude Code")).toBe(BRAND_CHART_COLORS.claude);
    expect(colorByName(a).get("Codex")).toBe(BRAND_CHART_COLORS.codex);
    expect(colorByName(b).get("Claude Code")).toBe(BRAND_CHART_COLORS.claude);
    expect(colorByName(b).get("Codex")).toBe(BRAND_CHART_COLORS.codex);
  });

  it("applies per-bar hash colors in breakdownBarOption without changing numeric data shape", () => {
    const colors = [
      openDimensionColor("project", "/work/alpha"),
      openDimensionColor("project", "/work/beta"),
    ];
    const option = breakdownBarOption(["alpha", "beta"], [100, 200], "dark", "tokens", colors);
    const series = (Array.isArray(option.series) ? option.series[0] : option.series) as {
      data?: unknown;
      itemStyle?: { color?: unknown };
    };
    expect(series.data).toEqual([100, 200]);
    expect(typeof series.itemStyle?.color).toBe("function");
    const resolve = series.itemStyle?.color as (params: { dataIndex: number }) => string;
    expect(resolve({ dataIndex: 0 })).toBe(colors[0]);
    expect(resolve({ dataIndex: 1 })).toBe(colors[1]);
  });
});
