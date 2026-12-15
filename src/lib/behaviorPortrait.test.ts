import { describe, expect, it } from "vitest";
import {
  EMPTY_BEHAVIOR_PORTRAIT,
  HEALTH_TAG_META,
  TOOL_CATEGORY_META,
  TOOL_CATEGORY_ORDER,
  healthScoreTone,
  toolCategoryTrendOption,
  topToolsBarOption,
} from "./behaviorPortrait";

describe("behaviorPortrait helpers", () => {
  it("defines all 9 tool categories and all 9 context health tags with distinct metadata", () => {
    expect(TOOL_CATEGORY_ORDER).toHaveLength(9);
    const colors = new Set(TOOL_CATEGORY_ORDER.map((cat) => TOOL_CATEGORY_META[cat].color));
    expect(colors.size).toBe(9);
    expect(Object.keys(HEALTH_TAG_META)).toHaveLength(9);
    expect(EMPTY_BEHAVIOR_PORTRAIT.message_histogram.bins).toHaveLength(6);
    expect(EMPTY_BEHAVIOR_PORTRAIT.active_duration_histogram.bins).toHaveLength(6);
    expect(EMPTY_BEHAVIOR_PORTRAIT.autonomy_histogram.bins).toHaveLength(6);
  });

  it("colors each top tool bar by its category and stacks 16-week category trend series", () => {
    const barOption = topToolsBarOption([
      {
        name: "Read",
        category: "read",
        call_count: 20,
        failure_count: 0,
        session_count: 5,
        share: 0.5,
      },
      {
        name: "mcp__github__search",
        category: "mcp",
        call_count: 20,
        failure_count: 2,
        session_count: 3,
        share: 0.5,
      },
    ]);
    const series = Array.isArray(barOption.series) ? barOption.series : [];
    const data = (series[0] as { data?: Array<{ itemStyle?: { color?: string } }> })?.data ?? [];
    expect(data).toHaveLength(2);
    expect(data[0]?.itemStyle?.color).toBe(TOOL_CATEGORY_META.mcp.color);
    expect(data[1]?.itemStyle?.color).toBe(TOOL_CATEGORY_META.read.color);

    const trendOption = toolCategoryTrendOption(
      [
        { week: "2026-W32", total_calls: 10, categories: { read: 6, shell: 4 } },
        { week: "2026-W33", total_calls: 5, categories: { read: 5 } },
      ],
      ["read", "shell"],
    );
    const trendSeries = Array.isArray(trendOption.series) ? trendOption.series : [];
    expect(trendSeries).toHaveLength(2);
    expect(healthScoreTone(82)).toBe("good");
    expect(healthScoreTone(62)).toBe("mid");
    expect(healthScoreTone(30)).toBe("warn");
    expect(healthScoreTone(null)).toBe("none");
  });
});
