import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import {
  FILTER_PRESETS_STORAGE_KEY,
  readFilterPresets,
  type SaveFilterPresetResult,
} from "../lib/filterPresets";
import { useFilterPresets } from "./useFilterPresets";

const EMPTY_FILTER = {
  from: null,
  to: null,
  projects: [],
  sources: [],
  models: [],
  providers: [],
};

describe("useFilterPresets hook seam", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  afterEach(() => {
    window.localStorage.clear();
  });

  it("safely recovers to empty list from corrupt localStorage, saves, overwrites, and removes presets", () => {
    window.localStorage.setItem(FILTER_PRESETS_STORAGE_KEY, "{corrupt");

    const { result } = renderHook(() => useFilterPresets());
    expect(result.current.presets).toEqual([]);

    let firstSave: SaveFilterPresetResult | undefined;
    act(() => {
      firstSave = result.current.savePreset({
        name: "本月核心",
        preset: "month",
        filter: { ...EMPTY_FILTER, projects: ["/work/app"], sources: ["claude"] },
      });
    });

    expect(firstSave?.saved?.name).toBe("本月核心");
    expect(result.current.presets).toHaveLength(1);
    expect(readFilterPresets()).toHaveLength(1);

    let overwrite: SaveFilterPresetResult | undefined;
    act(() => {
      overwrite = result.current.savePreset({
        name: "  本月核心 ",
        preset: "last_week",
        filter: { ...EMPTY_FILTER, sources: ["codex"] },
      });
    });

    expect(overwrite?.overwritten).toBe(true);
    expect(overwrite?.saved?.id).toBe(firstSave?.saved?.id);
    expect(result.current.presets).toHaveLength(1);
    expect(result.current.presets[0]?.preset).toBe("last_week");
    expect(result.current.presets[0]?.sources).toEqual(["codex"]);
    expect(readFilterPresets()[0]?.preset).toBe("last_week");

    const targetId = result.current.presets[0]?.id ?? "";
    act(() => {
      result.current.removePreset(targetId);
    });
    expect(result.current.presets).toEqual([]);
    expect(readFilterPresets()).toEqual([]);
  });
});
