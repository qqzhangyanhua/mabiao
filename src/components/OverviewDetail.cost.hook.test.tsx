import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { OverviewDto } from "../types";
import { OverviewDetail } from "./OverviewDetail";

vi.mock("../lib/echarts", () => ({
  ReactECharts: () => <div data-testid="donut" />,
}));

function overview(partial: Partial<OverviewDto> = {}): OverviewDto {
  return {
    total_tokens: 14,
    input_tokens: 8,
    output_tokens: 4,
    cache_read_tokens: 1,
    cache_creation_tokens: 1,
    reasoning_tokens: 0,
    session_count: 1,
    cost: null,
    cache_savings_usd: null,
    unpriced: true,
    cost_breakdown: { input: null, output: null, cache_read: null, cache_creation: null },
    cost_sources: { native: null, user: null, snapshot: null, unpriced_records: 1 },
    speed_premium_usd: 0,
    speed_tier_unmet: false,
    ...partial,
  };
}

function renderDetail(data: OverviewDto) {
  return render(
    <OverviewDetail
      data={data}
      projects={[]}
      sessions={[]}
      theme="dark"
      onOpenConversations={() => {}}
    />,
  );
}

describe("OverviewDetail cost composition", () => {
  afterEach(() => {
    cleanup();
  });

  it("starts on tokens and switches to cost slices that include premium and native", () => {
    renderDetail(
      overview({
        cost: 53,
        unpriced: false,
        speed_premium_usd: 22,
        cost_breakdown: { input: 11, output: 11, cache_read: 0, cache_creation: 0 },
        cost_sources: { native: 9, user: 33, snapshot: 11, unpriced_records: 0 },
      }),
    );
    expect(screen.getByRole("radio", { name: "Token" }).getAttribute("aria-checked")).toBe("true");
    expect(screen.getByText("输入 Token")).toBeTruthy();

    fireEvent.click(screen.getByRole("radio", { name: "费用" }));

    expect(screen.queryByText("输入 Token")).toBeNull();
    expect(screen.getByText("输入")).toBeTruthy();
    expect(screen.getByText("输出")).toBeTruthy();
    expect(screen.getByText("缓存读")).toBeTruthy();
    expect(screen.getByText("缓存写")).toBeTruthy();
    expect(screen.getByText("加速溢价")).toBeTruthy();
    expect(screen.getByText("原生整笔费用（未拆口径）")).toBeTruthy();
    expect(screen.getAllByText("$0.00").length).toBe(2);
  });

  it("shows an empty state when nothing in range is priced", () => {
    renderDetail(overview());
    fireEvent.click(screen.getByRole("radio", { name: "费用" }));
    expect(screen.getByText("当前范围的费用都还没定价")).toBeTruthy();
    expect(screen.getByText("配好单价后，这里会按输入、输出、缓存和加速溢价拆开。")).toBeTruthy();
    expect(screen.queryByText("输入")).toBeNull();
    expect(screen.queryByText("原生整笔费用（未拆口径）")).toBeNull();
  });

  it("shows one native block and does not invent four zero buckets", () => {
    renderDetail(
      overview({
        cost: 9,
        unpriced: false,
        cost_sources: { native: 9, user: null, snapshot: null, unpriced_records: 0 },
      }),
    );
    fireEvent.click(screen.getByRole("radio", { name: "费用" }));
    expect(screen.getByText("原生整笔费用（未拆口径）")).toBeTruthy();
    expect(
      screen.getByText("来源给的是整笔费用，没有输入、输出和缓存的分项，所以这里不拆成四档。"),
    ).toBeTruthy();
    expect(screen.queryByText("输入")).toBeNull();
    expect(screen.queryByText("缓存读")).toBeNull();
    expect(screen.queryByText("加速溢价")).toBeNull();
  });
});
