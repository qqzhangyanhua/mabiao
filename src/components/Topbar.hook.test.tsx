import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useFilterPresets } from "../hooks/useFilterPresets";
import { SHARED_FILTER_VIEWS, type FilterPreset } from "../lib/filterPresets";
import { customRangeFilter } from "../lib/format";
import { views } from "../lib/viewHash";
import type { Filter, FilterOptions } from "../types";
import { Topbar } from "./Topbar";

const EMPTY_FILTER: Filter = {
  from: null,
  to: null,
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

const EMPTY_OPTIONS: FilterOptions = {
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

describe("Topbar time range presets", () => {
  afterEach(() => {
    cleanup();
  });

  it("offers 昨天, 上周, and 上月 in the range dropdown and triggers onPreset", () => {
    const onPreset = vi.fn();
    render(
      <Topbar
        view="overview"
        filter={EMPTY_FILTER}
        preset="7"
        options={EMPTY_OPTIONS}
        disabled={false}
        onPreset={onPreset}
        onChange={() => {}}
        onRefresh={() => {}}
      />,
    );

    const trigger = screen.getByRole("button", { name: /^时间范围：/ });
    fireEvent.click(trigger);

    const yesterdayOption = screen.getByRole("option", { name: "昨天" });
    expect(screen.getByRole("option", { name: "上周" })).toBeTruthy();
    expect(screen.getByRole("option", { name: "上月" })).toBeTruthy();

    fireEvent.click(yesterdayOption);
    expect(onPreset).toHaveBeenCalledWith("yesterday");
  });

  it("displays Chinese labels on the selector trigger for yesterday, last_week, and last_month", () => {
    for (const [preset, label] of [
      ["yesterday", "昨天"],
      ["last_week", "上周"],
      ["last_month", "上月"],
    ] as const) {
      const { unmount } = render(
        <Topbar
          view="overview"
          filter={{
            ...EMPTY_FILTER,
            from: "2026-08-01T00:00:00.000Z",
            to: "2026-08-01T23:59:59.999Z",
          }}
          preset={preset}
          options={EMPTY_OPTIONS}
          disabled={false}
          onPreset={() => {}}
          onChange={() => {}}
          onRefresh={() => {}}
        />,
      );
      expect(screen.getByRole("button", { name: `时间范围：${label}` })).toBeTruthy();
      unmount();
    }
  });
});

function StatefulTopbarHarness({
  initialPreset = "month",
  initialFilter = EMPTY_FILTER,
  onApplyPresetSpy,
}: {
  initialPreset?: string;
  initialFilter?: Filter;
  onApplyPresetSpy?: (item: FilterPreset) => void;
}) {
  const [preset, setPreset] = useState(initialPreset);
  const [filter, setFilter] = useState(initialFilter);
  const { presets, savePreset, removePreset } = useFilterPresets();

  return (
    <Topbar
      view="overview"
      filter={filter}
      preset={preset}
      options={{
        projects: ["/repo/a", "/repo/b"],
        sources: ["claude", "codex"],
        models: ["claude-opus-4", "gpt-5"],
        providers: ["anthropic", "openai"],
      }}
      disabled={false}
      filterPresets={presets}
      onPreset={(next, range) => {
        setPreset(next);
        if (range) {
          setFilter((prev) => ({ ...prev, from: range.from, to: range.to }));
        }
      }}
      onChange={setFilter}
      onRefresh={() => {}}
      onApplyFilterPreset={(item) => {
        onApplyPresetSpy?.(item);
        setPreset(item.preset);
        const range =
          item.preset === "custom"
            ? customRangeFilter(item.customFrom ?? "", item.customTo ?? "")
            : { from: null, to: null };
        setFilter({
          from: range.from,
          to: range.to,
          projects: [...item.projects],
          sources: [...item.sources],
          models: [...item.models],
          providers: [...item.providers],
        });
      }}
      onSaveFilterPreset={savePreset}
      onDeleteFilterPreset={removePreset}
    />
  );
}

describe("Topbar filter presets", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    window.localStorage.clear();
  });

  it("renders the 筛选预设 trigger strictly on the 7 shared-filter views and never on the other 6 views", () => {
    const sharedSet = new Set(SHARED_FILTER_VIEWS);
    for (const view of views) {
      const { unmount } = render(
        <Topbar
          view={view}
          filter={EMPTY_FILTER}
          preset="7"
          options={EMPTY_OPTIONS}
          disabled={false}
          onPreset={() => {}}
          onChange={() => {}}
          onRefresh={() => {}}
        />,
      );
      const trigger = screen.queryByRole("button", { name: /^筛选预设/ });
      if (sharedSet.has(view)) {
        expect(trigger, `expected 筛选预设 on ${view}`).not.toBeNull();
      } else {
        expect(trigger, `did not expect 筛选预设 on ${view}`).toBeNull();
      }
      unmount();
    }
  });

  it("saves, highlights active match, drops highlight on dimension edit, applies, overwrites, and deletes presets", () => {
    const applySpy = vi.fn();
    render(
      <StatefulTopbarHarness
        initialPreset="month"
        initialFilter={{
          ...EMPTY_FILTER,
          projects: ["/repo/a"],
          sources: ["claude"],
        }}
        onApplyPresetSpy={applySpy}
      />,
    );

    const trigger = screen.getByRole("button", { name: "筛选预设" });
    expect(trigger.dataset.active).toBe("false");

    // Open dropdown and save current filter
    fireEvent.click(trigger);
    const input = screen.getByLabelText("筛选预设名称");
    fireEvent.change(input, { target: { value: "本月主力" } });
    fireEvent.click(screen.getByRole("button", { name: "保存" }));

    // Trigger immediately highlights with matched preset name
    const activeTrigger = screen.getByRole("button", { name: "筛选预设：本月主力" });
    expect(activeTrigger.dataset.active).toBe("true");
    expect(activeTrigger.textContent).toContain("本月主力");

    // Remove a single dimension chip -> active highlight drops immediately
    fireEvent.click(screen.getAllByTitle(/^移除 /)[0]);
    const unmatchedTrigger = screen.getByRole("button", { name: "筛选预设" });
    expect(unmatchedTrigger.dataset.active).toBe("false");

    // Re-apply saved preset from dropdown -> callback invoked, dropdown closes, active match restored
    fireEvent.click(screen.getByRole("button", { name: /^本月主力/ }));
    expect(applySpy).toHaveBeenCalledTimes(1);
    expect(applySpy.mock.calls[0]?.[0]).toMatchObject({
      name: "本月主力",
      preset: "month",
      projects: ["/repo/a"],
      sources: ["claude"],
    });
    expect(screen.queryByLabelText("筛选预设名称")).toBeNull();
    expect(screen.getByRole("button", { name: "筛选预设：本月主力" }).dataset.active).toBe("true");

    // Overwrite by same trimmed name after changing time preset to yesterday
    fireEvent.click(screen.getByRole("button", { name: /^时间范围：/ }));
    fireEvent.click(screen.getByRole("option", { name: "昨天" }));
    expect(screen.getByRole("button", { name: "筛选预设" }).dataset.active).toBe("false");

    fireEvent.click(screen.getByRole("button", { name: "筛选预设" }));
    fireEvent.change(screen.getByLabelText("筛选预设名称"), { target: { value: " 本月主力 " } });
    fireEvent.click(screen.getByRole("button", { name: "覆盖" }));

    expect(screen.getByRole("button", { name: "筛选预设：本月主力" }).dataset.active).toBe("true");
    expect(screen.getAllByRole("button", { name: /^删除预设 / })).toHaveLength(1);

    // Delete single preset
    fireEvent.click(screen.getByRole("button", { name: "删除预设 本月主力" }));
    expect(screen.getByText("暂无已保存预设")).toBeTruthy();
    expect(screen.getByRole("button", { name: "筛选预设" }).dataset.active).toBe("false");
  });

  it("consumes Escape in capture phase while dropdown is open so global clear-filters does not fire", () => {
    render(<StatefulTopbarHarness />);
    fireEvent.click(screen.getByRole("button", { name: "筛选预设" }));
    const input = screen.getByLabelText("筛选预设名称");
    input.focus();

    const globalClearSpy = vi.fn();
    const onWindowKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.defaultPrevented) {
        globalClearSpy();
      }
    };
    window.addEventListener("keydown", onWindowKeyDown);
    try {
      fireEvent.keyDown(input, { key: "Escape" });
      expect(screen.queryByLabelText("筛选预设名称")).toBeNull();
      expect(globalClearSpy).not.toHaveBeenCalled();
    } finally {
      window.removeEventListener("keydown", onWindowKeyDown);
    }
  });

  it("saves and matches custom range presets using local YYYY-MM-DD dates without UTC day shift", () => {
    const custom = customRangeFilter("2026-08-01", "2026-08-05");
    render(
      <StatefulTopbarHarness
        initialPreset="custom"
        initialFilter={{
          ...EMPTY_FILTER,
          ...custom,
          sources: ["codex"],
        }}
      />,
    );

    expect(screen.getByRole("button", { name: "开始日期" }).textContent).toBe("2026-08-01");
    expect(screen.getByRole("button", { name: "结束日期" }).textContent).toBe("2026-08-05");

    fireEvent.click(screen.getByRole("button", { name: "筛选预设" }));
    fireEvent.change(screen.getByLabelText("筛选预设名称"), { target: { value: "八月初" } });
    fireEvent.click(screen.getByRole("button", { name: "保存" }));

    expect(screen.getByRole("button", { name: "筛选预设：八月初" }).dataset.active).toBe("true");
    expect(screen.getByText("2026-08-01 ~ 2026-08-05 · Codex")).toBeTruthy();
  });

  it("shows inline alert when trying to save an unapplied custom range with empty bounds", () => {
    render(
      <StatefulTopbarHarness
        initialPreset="custom"
        initialFilter={{ ...EMPTY_FILTER, from: null, to: null }}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "筛选预设" }));
    fireEvent.change(screen.getByLabelText("筛选预设名称"), { target: { value: "未选区间" } });
    fireEvent.click(screen.getByRole("button", { name: "保存" }));

    expect(screen.getByRole("alert").textContent).toContain("自定义起止日期");
    expect(screen.getByText("暂无已保存预设")).toBeTruthy();
  });
});
