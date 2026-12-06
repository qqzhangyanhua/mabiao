import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import type { SeriesPoint } from "../types";
import { ActivityHeatmap } from "./ActivityHeatmap";
import { TokenDisplayBasisProvider } from "./TokenDisplayBasis";

function dayPoint(
  day: string,
  total: number,
  nonCache: number = total,
): SeriesPoint {
  return {
    bucket: day,
    total_tokens: total,
    input_tokens: nonCache,
    output_tokens: 0,
    cache_read_tokens: Math.max(0, total - nonCache),
    cache_creation_tokens: 0,
    reasoning_tokens: 0,
    cost: null,
    cache_savings_usd: null,
    non_cache_tokens: nonCache,
  };
}

function cellForDate(date: string): HTMLButtonElement {
  const button = screen.getByRole<HTMLButtonElement>("button", {
    name: new RegExp(`^${date} `),
  });
  return button;
}

describe("ActivityHeatmap small-sample linear vs quantile shading", () => {
  afterEach(() => {
    cleanup();
  });

  it("uses linear proportional shading for 7 non-zero days and quantile shading for 8 non-zero days", () => {
    const range = { from: "2026-08-03", to: "2026-08-16" };
    const sevenDays: SeriesPoint[] = [
      dayPoint("2026-08-03", 0),
      dayPoint("2026-08-04", 10),
      dayPoint("2026-08-05", 12),
      dayPoint("2026-08-06", 15),
      dayPoint("2026-08-07", 18),
      dayPoint("2026-08-08", 20),
      dayPoint("2026-08-09", 25),
      dayPoint("2026-08-10", 10_000),
    ];

    const { container, rerender } = render(
      <ActivityHeatmap points={sevenDays} range={range} />,
    );

    expect(container.querySelector(".heatmap")?.getAttribute("data-scale")).toBe("linear");
    expect(cellForDate("2026-08-09").className).toContain("heat-1");
    expect(cellForDate("2026-08-10").className).toContain("heat-4");

    const eightDays: SeriesPoint[] = [
      ...sevenDays,
      dayPoint("2026-08-11", 30),
    ];
    rerender(<ActivityHeatmap points={eightDays} range={range} />);

    expect(container.querySelector(".heatmap")?.getAttribute("data-scale")).toBe("quantile");
    expect(cellForDate("2026-08-09").className).toContain("heat-3");
    expect(cellForDate("2026-08-11").className).toContain("heat-4");
    expect(cellForDate("2026-08-10").className).toContain("heat-4");
  });

  it("switches to linear scale when without_cache basis reduces non-zero active days from 8 to 7", () => {
    const range = { from: "2026-08-03", to: "2026-08-16" };
    // 8 days with total > 0, but 2026-08-11 has only cache tokens (non_cache_tokens = 0)
    const points: SeriesPoint[] = [
      dayPoint("2026-08-04", 10, 10),
      dayPoint("2026-08-05", 12, 12),
      dayPoint("2026-08-06", 15, 15),
      dayPoint("2026-08-07", 18, 18),
      dayPoint("2026-08-08", 20, 20),
      dayPoint("2026-08-09", 25, 25),
      dayPoint("2026-08-10", 10_000, 10_000),
      dayPoint("2026-08-11", 30, 0),
    ];

    const { container, rerender } = render(
      <TokenDisplayBasisProvider basis="with_cache">
        <ActivityHeatmap points={points} range={range} />
      </TokenDisplayBasisProvider>,
    );
    expect(container.querySelector(".heatmap")?.getAttribute("data-scale")).toBe("quantile");
    expect(cellForDate("2026-08-09").className).toContain("heat-3");

    rerender(
      <TokenDisplayBasisProvider basis="without_cache">
        <ActivityHeatmap points={points} range={range} />
      </TokenDisplayBasisProvider>,
    );
    expect(container.querySelector(".heatmap")?.getAttribute("data-scale")).toBe("linear");
    expect(cellForDate("2026-08-09").className).toContain("heat-1");
    expect(cellForDate("2026-08-11").className).toContain("heat-0");
  });
});
