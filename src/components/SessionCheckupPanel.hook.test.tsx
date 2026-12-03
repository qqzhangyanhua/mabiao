import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Filter, SessionCheckupFinding } from "../types";
import { SessionCheckupPanel } from "./SessionCheckupPanel";

const invokeMock = vi.hoisted(() =>
  vi.fn<(cmd: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

const filter: Filter = {
  from: null,
  to: null,
  sources: [],
  models: [],
  projects: [],
  providers: [],
};

const finding: SessionCheckupFinding = {
  kind: "tool_loop",
  source: "claude",
  session_id: "s1",
  session_title: "修构建",
  summary: "连续 5 次调用 Read",
  event_id: "e1",
  event_sequence: 4,
  context_item_key: null,
};

describe("SessionCheckupPanel", () => {
  afterEach(() => {
    cleanup();
    invokeMock.mockReset();
  });

  it("opens the matching session from a finding", async () => {
    invokeMock.mockResolvedValue({ findings: [finding] });
    const onOpen = vi.fn();
    render(
      <SessionCheckupPanel
        filter={filter}
        search=""
        toolNames={[]}
        toolFailed={false}
        onOpen={onOpen}
      />,
    );
    fireEvent.click(await screen.findByRole("button", { name: /连续 5 次调用 Read/ }));
    expect(onOpen).toHaveBeenCalledWith(finding);
    const args = invokeMock.mock.calls[0]?.[1];
    expect(args?.query).toMatchObject({ tool_failed: false });
    expect(screen.getAllByText("没有命中").length).toBe(3);
    expect(screen.queryByText("洞察")).toBeNull();
  });
});
