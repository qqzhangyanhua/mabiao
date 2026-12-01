import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import TrayQuotaApp from "./TrayQuotaApp";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();
const hideMock = vi.fn<() => Promise<void>>(() => Promise.resolve());
const setSizeMock = vi.fn<() => Promise<void>>(() => Promise.resolve());

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(() => Promise.resolve(() => undefined)),
}));

vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({
    hide: hideMock,
    setSize: setSizeMock,
  }),
}));

describe("TrayQuotaApp quick action bar", () => {
  beforeEach(() => {
    window.localStorage.clear();
    Object.defineProperty(window, "matchMedia", {
      writable: true,
      configurable: true,
      value: vi.fn().mockImplementation((query: string) => ({
        matches: false,
        media: query,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
      })),
    });
    invokeMock.mockReset();
    hideMock.mockClear();
    setSizeMock.mockClear();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_official_quota") {
        return Promise.resolve({
          rows: [],
          undetected: [],
          alerts_enabled: false,
          hidden_providers: [],
          stale_after_minutes: 30,
        });
      }
      return Promise.resolve(null);
    });
  });

  afterEach(() => {
    cleanup();
    window.localStorage.clear();
  });

  it("renders all three quick actions even when collapsed and hides popup while invoking open_from_tray", async () => {
    render(<TrayQuotaApp />);
    await act(async () => {
      await Promise.resolve();
    });

    const mainBtn = screen.getByRole("button", { name: "打开主窗口" });
    const worktimeBtn = screen.getByRole("button", { name: "今日工作时间线" });
    const recentBtn = screen.getByRole("button", { name: "最近对话记录" });

    fireEvent.click(mainBtn);
    expect(hideMock).toHaveBeenCalledTimes(1);
    expect(invokeMock).toHaveBeenCalledWith("open_from_tray", { action: "show_main" });

    fireEvent.click(worktimeBtn);
    expect(hideMock).toHaveBeenCalledTimes(2);
    expect(invokeMock).toHaveBeenCalledWith("open_from_tray", { action: "today_work_timeline" });

    fireEvent.click(recentBtn);
    expect(hideMock).toHaveBeenCalledTimes(3);
    expect(invokeMock).toHaveBeenCalledWith("open_from_tray", { action: "recent_conversation" });

    // Collapse the quota list -> footer quick actions must remain visible and usable
    fireEvent.click(screen.getByRole("button", { name: "收起官方额度" }));
    expect(screen.getByRole("button", { name: "打开主窗口" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "今日工作时间线" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "最近对话记录" })).toBeTruthy();
  });
});
