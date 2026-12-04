import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import TrayQuotaApp from "../TrayQuotaApp";
import type { OfficialQuotaDto, OfficialQuotaRow, OfficialQuotaWindow } from "../types";
import { OfficialQuotaPanel } from "./OfficialQuotaPanel";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();
const setSizeMock = vi.fn<(size: unknown) => Promise<void>>();
const hideMock = vi.fn<() => Promise<void>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(() => Promise.resolve(() => undefined)),
}));

vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({
    setSize: (size: unknown) => setSizeMock(size),
    hide: () => hideMock(),
  }),
}));

vi.mock("@tauri-apps/api/dpi", () => ({
  LogicalSize: class LogicalSize {
    width: number;
    height: number;
    constructor(width: number, height: number) {
      this.width = width;
      this.height = height;
    }
  },
}));

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function makeWindow(kind: string, label: string, usedPercent: number): OfficialQuotaWindow {
  return {
    kind,
    label,
    used_percent: usedPercent,
    resets_at: "2026-11-30T15:00:00Z",
    used_amount: null,
    limit_amount: null,
    currency: null,
    exhaust: null,
  };
}

function makeQuota(rows: OfficialQuotaRow[]): OfficialQuotaDto {
  return {
    rows,
    alerts_enabled: true,
    stale_after_minutes: 10,
    undetected: [],
    hidden_providers: [],
  };
}

describe("OfficialQuotaPanel error disclosure and retry", () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  afterEach(() => {
    cleanup();
  });

  it("keeps cached windows and freshness badge while folding error details when cached windows exist", () => {
    const rawError = "HTTP 502 Bad Gateway: upstream timed out";
    const data = makeQuota([
      {
        provider: "claude",
        application: "Claude Code",
        windows: [makeWindow("session_5h", "5 小时", 42)],
        freshness: "official",
        captured_at: "2026-11-30T12:00:00Z",
        error: rawError,
        todo: null,
        plan: "Pro",
      },
    ]);

    render(<OfficialQuotaPanel data={data} onQuota={vi.fn()} onError={vi.fn()} />);

    expect(screen.getByText("5 小时")).toBeTruthy();
    expect(screen.getByText("42%")).toBeTruthy();
    expect(screen.getByText("上次成功")).toBeTruthy();
    expect(screen.getByRole("button", { name: "刷新 Claude Code 额度" })).toBeTruthy();

    const row = screen.getByText("5 小时").closest("li");
    expect(row?.classList.contains("tone-warn")).toBe(true);

    expect(screen.getByText("刷新失败，当前展示上次缓存")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "重试" })).toBeNull();

    const summary = screen.getByText("查看原因");
    const details = summary.closest("details");
    expect(details).not.toBeNull();
    expect(details?.open).toBe(false);
    expect(details?.textContent).toContain(rawError);
  });

  it("shows inline retry button sharing busy disabled state and folded details when no cached windows exist", async () => {
    const rawError = "token expired: HTTP 401 Unauthorized";
    const pending = deferred<OfficialQuotaDto>();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "refresh_official_quota_provider") {
        return pending.promise;
      }
      return Promise.resolve(null);
    });

    const data = makeQuota([
      {
        provider: "codex",
        application: "Codex",
        windows: [],
        freshness: "unavailable",
        captured_at: null,
        error: rawError,
        todo: null,
        plan: null,
      },
      {
        provider: "claude",
        application: "Claude Code",
        windows: [makeWindow("session_5h", "5 小时", 20)],
        freshness: "official",
        captured_at: "2026-11-30T12:00:00Z",
        error: null,
        todo: null,
        plan: "Pro",
      },
    ]);
    const refreshed = makeQuota([
      {
        ...data.rows[0],
        windows: [makeWindow("session_5h", "5 小时", 15)],
        freshness: "official",
        captured_at: "2026-11-30T12:05:00Z",
        error: null,
      },
      data.rows[1],
    ]);
    const onQuota = vi.fn();

    render(<OfficialQuotaPanel data={data} onQuota={onQuota} onError={vi.fn()} />);

    expect(screen.getByText("失败")).toBeTruthy();
    expect(screen.getByText("取数失败")).toBeTruthy();

    const details = screen.getByText("查看原因").closest("details");
    expect(details).not.toBeNull();
    expect(details?.open).toBe(false);
    expect(details?.textContent).toContain(rawError);

    const retryBtn = screen.getByRole<HTMLButtonElement>("button", { name: "重试" });
    const codexHeadRefresh = screen.getByRole<HTMLButtonElement>("button", {
      name: "刷新 Codex 额度",
    });
    const claudeHeadRefresh = screen.getByRole<HTMLButtonElement>("button", {
      name: "刷新 Claude Code 额度",
    });
    expect(retryBtn.disabled).toBe(false);

    fireEvent.click(retryBtn);

    expect(invokeMock).toHaveBeenCalledWith("refresh_official_quota_provider", {
      provider: "codex",
    });
    expect(retryBtn.disabled).toBe(true);
    expect(codexHeadRefresh.disabled).toBe(true);
    expect(claudeHeadRefresh.disabled).toBe(false);

    pending.resolve(refreshed);
    await waitFor(() => {
      expect(onQuota).toHaveBeenCalledWith(refreshed);
      expect(retryBtn.disabled).toBe(false);
    });
    expect(claudeHeadRefresh.disabled).toBe(false);
  });

  it("renders todo notices directly without folding or failure copy even when error is present", () => {
    const data = makeQuota([
      {
        provider: "custom:demo",
        application: "中转站",
        windows: [],
        freshness: "unavailable",
        captured_at: null,
        error: "HTTP 500 Internal Server Error",
        todo: "未配置密钥，请在设置页重新填写",
        plan: null,
      },
    ]);

    render(<OfficialQuotaPanel data={data} onQuota={vi.fn()} onError={vi.fn()} />);

    const todo = screen.getByText("未配置密钥，请在设置页重新填写");
    expect(todo.classList.contains("official-quota-todo")).toBe(true);
    expect(todo.closest("details")).toBeNull();
    expect(screen.queryByText("查看原因")).toBeNull();
    expect(screen.queryByText("刷新失败，当前展示上次缓存")).toBeNull();
    expect(screen.queryByText("取数失败")).toBeNull();
    expect(screen.queryByRole("button", { name: "重试" })).toBeNull();
  });
});

describe("TrayQuotaApp shared error disclosure and popup resize", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    setSizeMock.mockReset();
    setSizeMock.mockResolvedValue(undefined);
    hideMock.mockReset();
    hideMock.mockResolvedValue(undefined);
    window.localStorage.clear();
    Object.defineProperty(window, "matchMedia", {
      configurable: true,
      writable: true,
      value: vi.fn(() => ({
        matches: false,
        media: "(prefers-color-scheme: light)",
        onchange: null,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
        addListener: vi.fn(),
        removeListener: vi.fn(),
        dispatchEvent: vi.fn(),
      })),
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("shares error folding, inline force-retry, and resizes tray popup when error details toggle", async () => {
    const retryDeferred = deferred<OfficialQuotaDto>();
    const initialQuota = makeQuota([
      {
        provider: "claude",
        application: "Claude Code",
        windows: [makeWindow("session_5h", "5 小时", 68)],
        freshness: "stale",
        captured_at: "2026-11-30T12:00:00Z",
        error: "gateway timeout 504",
        todo: null,
        plan: "Pro",
      },
      {
        provider: "codex",
        application: "Codex",
        windows: [],
        freshness: "unavailable",
        captured_at: null,
        error: "connection reset by peer",
        todo: null,
        plan: null,
      },
      {
        provider: "custom:demo",
        application: "中转站",
        windows: [],
        freshness: "unavailable",
        captured_at: null,
        error: null,
        todo: "未配置密钥，请在设置页重新填写",
        plan: null,
      },
    ]);

    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_official_quota") {
        return Promise.resolve(initialQuota);
      }
      if (cmd === "refresh_official_quota_provider_force") {
        return retryDeferred.promise;
      }
      return Promise.resolve(null);
    });

    render(<TrayQuotaApp />);

    expect(await screen.findByText("刷新失败，当前展示上次缓存")).toBeTruthy();
    expect(screen.getByText("取数失败")).toBeTruthy();
    expect(screen.getByText("未配置密钥，请在设置页重新填写")).toBeTruthy();

    const retryBtn = screen.getByRole<HTMLButtonElement>("button", { name: "重试" });
    fireEvent.click(retryBtn);
    expect(invokeMock).toHaveBeenCalledWith("refresh_official_quota_provider_force", {
      provider: "codex",
    });
    expect(retryBtn.disabled).toBe(true);

    retryDeferred.resolve(initialQuota);
    await waitFor(() => {
      expect(retryBtn.disabled).toBe(false);
    });

    const sizeCallsBeforeToggle = setSizeMock.mock.calls.length;
    const summaries = screen.getAllByText("查看原因");
    const firstDetails = summaries[0].closest("details");
    expect(firstDetails).not.toBeNull();

    if (firstDetails) {
      firstDetails.open = true;
      fireEvent(firstDetails, new Event("toggle"));
    }

    await waitFor(() => {
      expect(setSizeMock.mock.calls.length).toBeGreaterThan(sizeCallsBeforeToggle);
    });
  });

  it("keeps the tray popup a plain per-account list when one provider has two snapshots", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_official_quota") {
        return Promise.resolve(
          makeQuota([
            {
              provider: "codex",
              application: "本机 Codex",
              windows: [makeWindow("session_5h", "5 小时", 80)],
              freshness: "official",
              captured_at: "2026-11-30T12:00:00Z",
              error: null,
              todo: null,
              plan: null,
            },
            {
              provider: "acct:codex:aaaaaaaaaaaaaaaa",
              application: "Codex · 工作号",
              windows: [makeWindow("session_5h", "5 小时", 40)],
              freshness: "official",
              captured_at: "2026-11-30T12:00:00Z",
              error: null,
              todo: null,
              plan: null,
            },
          ]),
        );
      }
      return Promise.resolve(null);
    });

    render(<TrayQuotaApp />);

    expect(await screen.findByText("本机 Codex")).toBeTruthy();
    expect(screen.getByText("Codex · 工作号")).toBeTruthy();
    expect(screen.queryByText("已汇总 2 / 2 账号")).toBeNull();
    expect(document.querySelector("[data-quota-summary]")).toBeNull();
  });
});
