import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AppearanceSettingsPanel } from "./components/AppearanceSettingsPanel";
import { resetDisplayCurrency } from "./lib/format";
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
    resetDisplayCurrency();
  });

  it("renders today's spend and monthly budget progress bar at the top of the tray popup with display currency", async () => {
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
      if (cmd === "get_tray_summary") {
        return Promise.resolve({
          today_cost: 5,
          today_unpriced: false,
          budget_status: {
            monthly_budget: 100,
            month: "2026-08",
            days_elapsed: 16,
            days_in_month: 31,
            month_to_date_cost: 80,
            unpriced: false,
            projected_month_cost: 155,
            percent_used: 80,
            percent_projected: 155,
            thresholds: [50, 80, 100],
            display_currency_symbol: "¥",
            display_currency_rate: 7,
          },
        });
      }
      return Promise.resolve(null);
    });

    render(<TrayQuotaApp />);
    expect(await screen.findByText("¥35.00")).toBeTruthy();
    expect(screen.getByText(/¥560\.00 \/ ¥700\.00（80%）/)).toBeTruthy();
    expect(screen.getByRole("progressbar", { name: "本月预算进度" })).toBeTruthy();
  });

  it("toggles menu bar title text switch in AppearanceSettingsPanel via get_tray_config / save_tray_config", async () => {
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "get_tray_config") {
        return Promise.resolve({ show_tray_title: true });
      }
      if (cmd === "save_tray_config") {
        return Promise.resolve((args as { config: { show_tray_title: boolean } }).config);
      }
      return Promise.resolve(null);
    });

    render(
      <AppearanceSettingsPanel
        themeMode="system"
        autoRefresh="0"
        onThemeModeChange={vi.fn()}
        onAutoRefreshChange={vi.fn()}
      />,
    );

    const toggle = await screen.findByRole("switch", { name: "菜单栏文字" });
    expect(toggle.getAttribute("aria-checked")).toBe("true");
    fireEvent.click(toggle);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("save_tray_config", {
        config: { show_tray_title: false },
      });
      expect(toggle.getAttribute("aria-checked")).toBe("false");
    });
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
