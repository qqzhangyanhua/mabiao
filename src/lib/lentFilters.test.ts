import { describe, expect, it } from "vitest";
import type { ViewScope } from "../hooks/usage/viewFreshness";
import type { Filter } from "../types";
import {
  annotatedFilterChips,
  diffDimensionPatch,
  dropAllLentDimensions,
  dropLentDimension,
  dropLentRange,
  effectiveViewScope,
  lentRangeLabel,
  mergeLentFilter,
  removeLentChip,
  withExplicitDimension,
} from "./lentFilters";

const BASE_FILTER: Filter = {
  from: "2026-08-01T00:00:00.000Z",
  to: "2026-08-07T23:59:59.999Z",
  projects: ["/repo/a"],
  sources: ["claude"],
  models: [],
  providers: [],
};

const BASE_SCOPE: ViewScope = {
  preset: "7",
  filter: BASE_FILTER,
};

describe("lentFilters pure state transitions", () => {
  it("overlays lent dimensions and range only on the owning view without mutating explicit scope", () => {
    const lent = mergeLentFilter(
      null,
      "overview",
      {
        models: ["claude-sonnet-4"],
        range: {
          preset: "custom",
          from: "2026-08-05T00:00:00.000Z",
          to: "2026-08-05T23:59:59.999Z",
        },
      },
      "chart",
    );

    const onOverview = effectiveViewScope(BASE_SCOPE, "overview", lent);
    expect(onOverview.preset).toBe("custom");
    expect(onOverview.filter.from).toBe("2026-08-05T00:00:00.000Z");
    expect(onOverview.filter.models).toEqual(["claude-sonnet-4"]);
    expect(onOverview.filter.sources).toEqual(["claude"]);
    expect(onOverview.filter.projects).toEqual(["/repo/a"]);

    // On another view, base scope is completely unaffected
    expect(effectiveViewScope(BASE_SCOPE, "model", lent)).toBe(BASE_SCOPE);
    expect(BASE_SCOPE.filter.models).toEqual([]);
    expect(lentRangeLabel(lent, "overview")).toBe("2026-08-05 ~ 2026-08-05");
    expect(lentRangeLabel(lent, "model")).toBeNull();
  });

  it("annotates explicit vs lent chips and restores explicit values when lent chips or dimensions are dropped", () => {
    const lent = mergeLentFilter(
      null,
      "overview",
      { models: ["claude-sonnet-4", "gpt-5"] },
      "rank",
    );
    const effective = effectiveViewScope(BASE_SCOPE, "overview", lent);
    const chips = annotatedFilterChips(effective.filter, "overview", lent);

    expect(chips.map((c) => `${c.kind}:${c.value}:${c.lent ? "lent" : "explicit"}`)).toEqual([
      "project:/repo/a:explicit",
      "source:claude:explicit",
      "model:claude-sonnet-4:lent",
      "model:gpt-5:lent",
    ]);

    const afterOne = removeLentChip(lent, {
      id: "model:claude-sonnet-4",
      kind: "model",
      value: "claude-sonnet-4",
    });
    expect(afterOne?.patch.models).toEqual(["gpt-5"]);

    const afterAll = removeLentChip(afterOne, {
      id: "model:gpt-5",
      kind: "model",
      value: "gpt-5",
    });
    expect(afterAll).toBeNull();

    const withRangeAndModel = mergeLentFilter(
      lent,
      "overview",
      { range: { preset: "custom", from: "2026-08-03T00:00:00.000Z", to: "2026-08-03T23:59:59.999Z" } },
      "chart",
    );
    expect(dropLentDimension(withRangeAndModel, "model")?.patch.models).toBeUndefined();
    expect(dropLentDimension(withRangeAndModel, "model")?.patch.range).toBeDefined();
    expect(dropLentRange(withRangeAndModel)?.patch.range).toBeUndefined();
    expect(dropAllLentDimensions(withRangeAndModel)?.patch.models).toBeUndefined();
    expect(dropAllLentDimensions(withRangeAndModel)?.patch.range).toBeDefined();
  });

  it("computes dimension diffs for cross-view deep links and explicit dimension updates", () => {
    const patch = diffDimensionPatch(BASE_FILTER, {
      ...BASE_FILTER,
      models: ["gpt-5"],
    });
    expect(patch).toEqual({ models: ["gpt-5"] });

    expect(withExplicitDimension(BASE_FILTER, "provider", ["anthropic"]).providers).toEqual([
      "anthropic",
    ]);
    expect(withExplicitDimension(BASE_FILTER, "provider", ["anthropic"]).sources).toEqual([
      "claude",
    ]);
  });
});
