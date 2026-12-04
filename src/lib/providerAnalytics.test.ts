import { describe, expect, it } from "vitest";
import {
  channelCountSubtitle,
  filterAndSortProviders,
  nextProviderSort,
} from "./providerAnalytics";
import type { ProviderRow } from "../types";

function makeRow(overrides: Partial<ProviderRow> & { provider: string }): ProviderRow {
  const { provider, ...rest } = overrides;
  return {
    provider,
    display_name: provider || "（未标注）",
    channel: "official",
    call_count: 10,
    session_count: 2,
    model_count: 1,
    source_count: 1,
    input_tokens: 1000,
    output_tokens: 200,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    total_tokens: 1200,
    share: 0.5,
    cost: 1.5,
    cache_savings_usd: null,
    unpriced: false,
    cache_hit_rate: null,
    ttft_ms: null,
    tokens_per_second: null,
    top_models: [],
    sources: [],
    ...rest,
  };
}

describe("providerAnalytics helpers", () => {
  const rows: ProviderRow[] = [
    makeRow({
      provider: "anthropic",
      channel: "official",
      total_tokens: 5000,
      cost: 4.2,
      cache_hit_rate: 0.82,
      ttft_ms: 900,
      tokens_per_second: 72,
      top_models: [
        {
          name: "claude-sonnet-4",
          total_tokens: 5000,
          share: 1,
          cost: 4.2,
          cache_savings_usd: null,
          unpriced: false,
          priced_tokens: 5000,
        },
      ],
      sources: ["claude"],
    }),
    makeRow({
      provider: "openrouter",
      channel: "relay",
      total_tokens: 3000,
      cost: 2.1,
      cache_hit_rate: 0.25,
      ttft_ms: 420,
      tokens_per_second: 110,
      top_models: [
        {
          name: "gpt-5",
          total_tokens: 3000,
          share: 1,
          cost: 2.1,
          cache_savings_usd: null,
          unpriced: false,
          priced_tokens: 3000,
        },
      ],
      sources: ["opencode"],
    }),
    makeRow({
      provider: "",
      display_name: "（未标注）",
      channel: "unlabeled",
      total_tokens: 1000,
      cost: null,
      unpriced: true,
      cache_hit_rate: null,
      ttft_ms: null,
      tokens_per_second: null,
      sources: ["codex"],
    }),
  ];

  it("filters by channel and matches search across provider, model, and source", () => {
    expect(
      filterAndSortProviders(rows, "relay", "", "total_tokens", "desc").map((r) => r.provider),
    ).toEqual(["openrouter"]);
    expect(
      filterAndSortProviders(rows, "all", "claude-sonnet", "total_tokens", "desc").map(
        (r) => r.provider,
      ),
    ).toEqual(["anthropic"]);
    expect(
      filterAndSortProviders(rows, "all", "opencode", "total_tokens", "desc").map(
        (r) => r.provider,
      ),
    ).toEqual(["openrouter"]);
  });

  it("keeps null values at the end when sorting nullable metrics in either direction", () => {
    expect(
      filterAndSortProviders(rows, "all", "", "ttft_ms", "asc").map((r) => r.provider),
    ).toEqual(["openrouter", "anthropic", ""]);
    expect(
      filterAndSortProviders(rows, "all", "", "ttft_ms", "desc").map((r) => r.provider),
    ).toEqual(["anthropic", "openrouter", ""]);
    expect(
      filterAndSortProviders(rows, "all", "", "cost", "asc").map((r) => r.provider),
    ).toEqual(["openrouter", "anthropic", ""]);
  });

  it("picks intuitive default sort directions and toggles on repeat clicks", () => {
    expect(nextProviderSort("total_tokens", "desc", "ttft_ms")).toEqual({
      sortBy: "ttft_ms",
      sortDir: "asc",
    });
    expect(nextProviderSort("ttft_ms", "asc", "ttft_ms")).toEqual({
      sortBy: "ttft_ms",
      sortDir: "desc",
    });
    expect(nextProviderSort("ttft_ms", "desc", "cost")).toEqual({
      sortBy: "cost",
      sortDir: "desc",
    });
  });

  it("formats channel counts for the KPI subtitle", () => {
    expect(
      channelCountSubtitle([
        {
          channel: "official",
          provider_count: 3,
          call_count: 30,
          total_tokens: 1000,
          share: 0.7,
          cost: 2,
          unpriced: false,
        },
        {
          channel: "relay",
          provider_count: 2,
          call_count: 10,
          total_tokens: 400,
          share: 0.3,
          cost: 1,
          unpriced: false,
        },
      ]),
    ).toBe("官方 3 · 中转 2");
    expect(channelCountSubtitle([])).toBeUndefined();
  });
});
