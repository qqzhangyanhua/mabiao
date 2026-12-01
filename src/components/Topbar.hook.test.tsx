import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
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
