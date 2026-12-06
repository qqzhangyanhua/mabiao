import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { toDateValue } from "../lib/calendar";
import { weekDaysEnding } from "../lib/workTimelineWeek";
import type { WorkTimelineDto } from "../types";
import { WorkTimeline } from "./WorkTimeline";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

function dto(day: string): WorkTimelineDto {
  return {
    day,
    total_tokens: 10,
    segment_count: 1,
    turn_count: 1,
    ai_exec_minutes: 30,
    active_minutes: 6,
    peak_parallel: 1,
    parallel_intensity: 1,
    segments: [
      {
        session_id: `s-${day}`,
        source: "codex",
        project: "/workspace/mabiao",
        model: "gpt-5",
        start: `${day}T01:00:00.000Z`,
        end: `${day}T02:00:00.000Z`,
        total_tokens: 10,
        cost: 2,
        unpriced: false,
      },
    ],
  };
}

describe("WorkTimeline week and refresh", () => {
  afterEach(() => {
    cleanup();
    invokeMock.mockReset();
  });

  it("jumps to today, refetches on revision, and loads seven days in week view", async () => {
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "get_work_timeline") {
        const day = (args as { day?: string } | undefined)?.day ?? "";
        return Promise.resolve(dto(day));
      }
      return Promise.resolve(null);
    });

    const { rerender } = render(<WorkTimeline initialDay="2026-08-15" revision={1} />);
    expect(await screen.findByText("2026-08-15")).toBeTruthy();
    expect(await screen.findByText("$2.00")).toBeTruthy();
    expect(invokeMock).toHaveBeenCalledWith("get_work_timeline", { day: "2026-08-15" });

    rerender(<WorkTimeline initialDay="2026-08-15" revision={2} />);
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledTimes(2);
    });

    fireEvent.click(screen.getByRole("radio", { name: "周" }));
    await waitFor(() => {
      for (const day of weekDaysEnding("2026-08-15")) {
        expect(invokeMock).toHaveBeenCalledWith("get_work_timeline", { day });
      }
      expect(screen.getByRole("button", { name: /2026-08-15/ })).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "今天" }));
    const today = toDateValue(new Date());
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("get_work_timeline", { day: today });
    });
  });
});
