import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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
    expect(screen.queryByRole("button", { name: "切换账号" })).toBeNull();
    expect(screen.queryByRole("button", { name: "添加账号" })).toBeNull();
    expect(screen.getByRole("button", { name: "快速切换到 Codex · 工作号" })).toBeTruthy();
  });

  it("supports compact quick-switch with undo in tray popup and hides switch controls while arranging", async () => {
    const initial = makeQuota([
      {
        provider: "acct:antigravity:1111111111111111",
        base_provider: "antigravity",
        account_label: "main@gmail.com",
        application: "Antigravity · main@gmail.com",
        windows: [makeWindow("gemini_5h", "Gemini · 5h", 85)],
        freshness: "official",
        captured_at: "2026-12-17T04:00:00Z",
        error: null,
        todo: null,
        plan: "Pro",
        is_active_local: true,
      },
      {
        provider: "acct:antigravity:2222222222222222",
        base_provider: "antigravity",
        account_label: "backup@gmail.com",
        application: "Antigravity · backup@gmail.com",
        windows: [makeWindow("gemini_5h", "Gemini · 5h", 15)],
        freshness: "official",
        captured_at: "2026-12-17T04:00:00Z",
        error: null,
        todo: null,
        plan: "Pro",
        is_active_local: false,
      },
      {
        provider: "claude",
        application: "Claude Code",
        windows: [makeWindow("session_5h", "5 小时", 20)],
        freshness: "official",
        captured_at: "2026-12-17T04:00:00Z",
        error: null,
        todo: null,
        plan: "Pro",
        is_active_local: true,
      },
    ]);
    const switched = makeQuota(
      initial.rows.map((row) =>
        row.base_provider === "antigravity"
          ? { ...row, is_active_local: row.provider === "acct:antigravity:2222222222222222" }
          : row,
      ),
    );
    let switchCalls = 0;
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "get_official_quota") {
        return Promise.resolve(initial);
      }
      if (cmd === "refresh_official_quota_provider_force") {
        return Promise.resolve(initial);
      }
      if (cmd === "switch_quota_account") {
        switchCalls += 1;
        const id = (args as { id: string }).id;
        return Promise.resolve({
          switched_id: id,
          provider: "antigravity",
          account_name: switchCalls === 1 ? "backup@gmail.com" : "main@gmail.com",
          target_path: "keychain://gemini/antigravity",
          previous_account_id:
            switchCalls === 1
              ? "acct:antigravity:1111111111111111"
              : "acct:antigravity:2222222222222222",
          auto_saved_previous: false,
          backed_up_original: false,
          note:
            switchCalls === 1
              ? "已将 AGY / Antigravity 钥匙串切换到「backup@gmail.com」"
              : "已将 AGY / Antigravity 钥匙串切换到「main@gmail.com」",
          panel: { accounts: [] },
          quota: switchCalls === 1 ? switched : initial,
        });
      }
      return Promise.resolve(null);
    });

    render(<TrayQuotaApp />);

    const mainRow = (await screen.findByText("Antigravity · main@gmail.com")).closest("li")!;
    const backupRow = screen.getByText("Antigravity · backup@gmail.com").closest("li")!;
    const claudeRow = screen.getByText("Claude Code").closest("li")!;

    expect(within(mainRow).getByText("当前")).toBeTruthy();
    expect(within(claudeRow).queryByText("当前")).toBeNull();
    expect(within(claudeRow).queryByRole("button", { name: /^快速切换到/ })).toBeNull();

    // 单行强制刷新成功后展示短暂绿色对勾反馈。
    const mainRefresh = within(mainRow).getByRole("button", {
      name: "刷新 Antigravity · main@gmail.com 额度",
    });
    fireEvent.click(mainRefresh);
    await waitFor(() => {
      expect(mainRefresh.classList.contains("is-ok")).toBe(true);
    });

    // 托盘内一键快速切号，不折叠当前行，并弹出带「切回上一个」的紧凑横幅。
    const quickSwitchBtn = within(backupRow).getByRole("button", {
      name: "快速切换到 Antigravity · backup@gmail.com",
    });
    fireEvent.click(quickSwitchBtn);
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("switch_quota_account", {
        id: "acct:antigravity:2222222222222222",
      });
    });
    expect(backupRow.classList.contains("is-open")).toBe(true);
    const status = await screen.findByRole("status");
    expect(status.textContent).toContain("backup@gmail.com");

    // 切回上一个
    fireEvent.click(within(status).getByRole("button", { name: "切回上一个" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("switch_quota_account", {
        id: "acct:antigravity:1111111111111111",
      });
    });

    // 进入「调整排序」时隐藏快速切换按钮，完成后恢复。
    fireEvent.click(screen.getByRole("button", { name: "调整排序" }));
    expect(screen.queryByRole("button", { name: /^快速切换到/ })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "完成排序" }));
    expect(
      screen.getByRole("button", { name: "快速切换到 Antigravity · backup@gmail.com" }),
    ).toBeTruthy();
  });
});

describe("OfficialQuotaPanel overview multi-account switching and add account", () => {
  beforeEach(() => {
    invokeMock.mockReset();
  });

  afterEach(() => {
    cleanup();
  });

  it("shows current badge and switch button only for multi-account groups, supports switch + undo", async () => {
    const switchDeferred = deferred<unknown>();
    const initial = makeQuota([
      {
        provider: "acct:antigravity:1111111111111111",
        base_provider: "antigravity",
        account_label: "qq939593210@gmail.com",
        application: "Antigravity · qq939593210@gmail.com",
        windows: [makeWindow("gemini_5h", "Gemini · 5h", 0), makeWindow("gemini_weekly", "Gemini · 周", 21)],
        freshness: "official",
        captured_at: "2026-11-30T12:00:00Z",
        error: null,
        todo: null,
        plan: "Pro",
        is_active_local: true,
      },
      {
        provider: "acct:antigravity:2222222222222222",
        base_provider: "antigravity",
        account_label: "alt@gmail.com",
        application: "Antigravity · alt@gmail.com",
        windows: [makeWindow("gemini_5h", "Gemini · 5h", 0), makeWindow("gemini_weekly", "Gemini · 周", 5)],
        freshness: "official",
        captured_at: "2026-11-30T12:00:00Z",
        error: null,
        todo: null,
        plan: "Pro",
        is_active_local: false,
      },
      {
        provider: "claude",
        application: "Claude Code",
        windows: [makeWindow("session_5h", "5 小时", 30)],
        freshness: "official",
        captured_at: "2026-11-30T12:00:00Z",
        error: null,
        todo: null,
        plan: "Pro",
        is_active_local: true,
      },
    ]);
    const switched = makeQuota(
      initial.rows.map((row) =>
        row.base_provider === "antigravity"
          ? { ...row, is_active_local: row.provider === "acct:antigravity:2222222222222222" }
          : row,
      ),
    );
    const onQuota = vi.fn();
    let callCount = 0;
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "switch_quota_account") {
        callCount += 1;
        const id = (args as { id: string }).id;
        if (callCount === 1) {
          return switchDeferred.promise;
        }
        return Promise.resolve({
          switched_id: id,
          provider: "antigravity",
          account_name: "qq939593210@gmail.com",
          target_path: "keychain://gemini/antigravity",
          previous_account_id: "acct:antigravity:2222222222222222",
          auto_saved_previous: false,
          backed_up_original: false,
          note: "已将 AGY / Antigravity 钥匙串切换到「qq939593210@gmail.com」（未改动桌面端 state.vscdb）",
          panel: { accounts: [] },
          quota: initial,
        });
      }
      return Promise.resolve(null);
    });

    render(<OfficialQuotaPanel data={initial} onQuota={onQuota} onError={vi.fn()} />);

    const currentRow = document.querySelector<HTMLElement>(
      '[data-quota-provider="acct:antigravity:1111111111111111"]',
    )!;
    const altRow = document.querySelector<HTMLElement>(
      '[data-quota-provider="acct:antigravity:2222222222222222"]',
    )!;
    const singleClaudeRow = document.querySelector<HTMLElement>('[data-quota-provider="claude"]')!;

    // 多账号组中，当前账号标「当前」+ 高亮，非当前账号提供「切换账号」；单账号组不展示切换按钮或当前徽章。
    expect(currentRow.classList.contains("is-current")).toBe(true);
    expect(within(currentRow).getByText("当前")).toBeTruthy();
    expect(within(currentRow).getByText("当前使用中")).toBeTruthy();
    expect(within(currentRow).queryByRole("button", { name: "切换账号" })).toBeNull();

    expect(altRow.classList.contains("is-current")).toBe(false);
    const switchBtn = within(altRow).getByRole<HTMLButtonElement>("button", { name: "切换账号" });
    expect(switchBtn.title).toContain("AGY / Antigravity");

    expect(singleClaudeRow.classList.contains("is-current")).toBe(false);
    expect(within(singleClaudeRow).queryByText("当前")).toBeNull();
    expect(within(singleClaudeRow).queryByRole("button", { name: "切换账号" })).toBeNull();

    // 点击切换：进入切换中态并禁用按钮，完成后更新快照并弹出带「切回上一个」的状态横幅。
    fireEvent.click(switchBtn);
    expect(invokeMock).toHaveBeenCalledWith("switch_quota_account", {
      id: "acct:antigravity:2222222222222222",
    });
    expect(within(altRow).getByRole<HTMLButtonElement>("button", { name: "切换中…" }).disabled).toBe(
      true,
    );

    switchDeferred.resolve({
      switched_id: "acct:antigravity:2222222222222222",
      provider: "antigravity",
      account_name: "alt@gmail.com",
      target_path: "keychain://gemini/antigravity",
      previous_account_id: "acct:antigravity:1111111111111111",
      auto_saved_previous: false,
      backed_up_original: false,
      note: "已将 AGY / Antigravity 钥匙串切换到「alt@gmail.com」（未改动桌面端 state.vscdb）",
      panel: { accounts: [] },
      quota: switched,
    });

    await waitFor(() => {
      expect(onQuota).toHaveBeenCalledWith(switched);
    });
    const status = await screen.findByRole("status");
    expect(status.textContent).toContain("alt@gmail.com");

    fireEvent.click(screen.getByRole("button", { name: "切回上一个" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("switch_quota_account", {
        id: "acct:antigravity:1111111111111111",
      });
    });
  });

  it("supports launching isolated IDE instances for profile_dir accounts in multi-account groups", async () => {
    const data = makeQuota([
      {
        provider: "devin",
        application: "Devin",
        windows: [makeWindow("monthly", "月度", 40)],
        freshness: "official",
        captured_at: "2026-11-30T12:00:00Z",
        error: null,
        todo: null,
        plan: null,
        is_active_local: true,
      },
      {
        provider: "acct:devin:3333333333333333",
        base_provider: "devin",
        account_label: "隔离号",
        application: "Devin · 隔离号",
        windows: [makeWindow("monthly", "月度", 10)],
        freshness: "official",
        captured_at: "2026-11-30T12:00:00Z",
        error: null,
        todo: null,
        plan: null,
        has_profile_dir: true,
      },
    ]);
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "launch_quota_account_instance") {
        return Promise.resolve("已启动 Windsurf 隔离实例（隔离号）");
      }
      return Promise.resolve(null);
    });

    render(<OfficialQuotaPanel data={data} onQuota={vi.fn()} onError={vi.fn()} />);

    const launchBtn = screen.getByRole("button", { name: "启动实例" });
    fireEvent.click(launchBtn);
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("launch_quota_account_instance", {
        id: "acct:devin:3333333333333333",
      });
    });
    expect((await screen.findByRole("status")).textContent).toContain("已启动 Windsurf 隔离实例");
  });

  it("allows adding quota accounts directly from overview even when empty and refreshes quota on save", async () => {
    const emptyData = makeQuota([]);
    const afterAdd = makeQuota([
      {
        provider: "acct:codex:4444444444444444",
        base_provider: "codex",
        account_label: "工作号",
        application: "Codex · 工作号",
        windows: [makeWindow("session_5h", "5 小时", 12)],
        freshness: "official",
        captured_at: "2026-11-30T12:05:00Z",
        error: null,
        todo: null,
        plan: "Plus",
      },
    ]);
    const onQuota = vi.fn();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "import_quota_account_json") {
        return Promise.resolve({
          saved_id: "acct:codex:4444444444444444",
          enabled: true,
          panel: { accounts: [] },
        });
      }
      if (cmd === "get_official_quota") {
        return Promise.resolve(afterAdd);
      }
      return Promise.resolve(null);
    });

    render(<OfficialQuotaPanel data={emptyData} onQuota={onQuota} onError={vi.fn()} />);

    fireEvent.click(screen.getByRole("button", { name: "添加账号" }));
    const dialog = screen.getByRole("dialog", { name: "添加 Codex 额度账号" });
    fireEvent.click(within(dialog).getByRole("radio", { name: "粘贴凭证" }));
    fireEvent.change(within(dialog).getByLabelText("凭证内容"), {
      target: { value: '{"tokens":{"access_token":"tok","account_id":"acct_work"}}' },
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "导入凭证" }));

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("import_quota_account_json", {
        provider: "codex",
        content: '{"tokens":{"access_token":"tok","account_id":"acct_work"}}',
        name: null,
      });
      expect(invokeMock).toHaveBeenCalledWith("get_official_quota", undefined);
      expect(onQuota).toHaveBeenCalledWith(afterAdd);
    });
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });
  });

  it("shows reloadable error state instead of infinite loading when initial load fails", async () => {
    const onRetryLoad = vi.fn().mockResolvedValue(undefined);
    render(
      <OfficialQuotaPanel
        data={null}
        loadError="SQLite busy"
        onRetryLoad={onRetryLoad}
        onQuota={vi.fn()}
        onError={vi.fn()}
      />,
    );

    expect(screen.getByText("官方额度加载失败")).toBeTruthy();
    expect(screen.getByText("SQLite busy")).toBeTruthy();
    expect(screen.queryByText("正在读取官方额度…")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "重新加载" }));
    await waitFor(() => {
      expect(onRetryLoad).toHaveBeenCalledTimes(1);
    });
  });

  it("offers inline force retry on cooldown rows and inline recovery on auth-expired rows", async () => {
    const data = makeQuota([
      {
        provider: "claude",
        application: "Claude Code",
        windows: [makeWindow("session_5h", "5 小时", 55)],
        freshness: "stale",
        captured_at: "2026-11-30T12:00:00Z",
        error: "Claude 刚取数失败，10 分钟后自动重试；期间显示的是上次结果",
        todo: null,
        plan: "Pro",
      },
      {
        provider: "acct:antigravity:9999999999999999",
        base_provider: "antigravity",
        account_label: "ag@example.com",
        application: "Antigravity · ag@example.com",
        windows: [makeWindow("gemini_5h", "Gemini · 5h", 10)],
        freshness: "stale",
        captured_at: "2026-11-30T12:00:00Z",
        error: "Antigravity 登录已失效，请重新打开客户端登录",
        todo: null,
        plan: "Pro",
      },
    ]);
    const recovered = makeQuota([
      { ...data.rows[0], error: null, freshness: "official" },
      data.rows[1],
    ]);
    const onQuota = vi.fn();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "refresh_official_quota_provider_force") {
        return Promise.resolve(recovered);
      }
      return Promise.resolve(null);
    });

    render(<OfficialQuotaPanel data={data} onQuota={onQuota} onError={vi.fn()} />);

    const claudeRow = document.querySelector<HTMLElement>('[data-quota-provider="claude"]')!;
    expect(within(claudeRow).getByText("冷却中，当前展示上次缓存")).toBeTruthy();
    fireEvent.click(within(claudeRow).getByRole("button", { name: "强制重试" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("refresh_official_quota_provider_force", {
        provider: "claude",
      });
      expect(onQuota).toHaveBeenCalledWith(recovered);
    });

    const agRow = document.querySelector<HTMLElement>(
      '[data-quota-provider="acct:antigravity:9999999999999999"]',
    )!;
    fireEvent.click(within(agRow).getByRole("button", { name: "重新授权" }));
    expect(screen.getByRole("dialog", { name: "添加 Antigravity 额度账号" })).toBeTruthy();
  });

  it("surfaces failed/cooling summary after refreshAll and allows force-retrying failed items", async () => {
    const initial = makeQuota([
      {
        provider: "claude",
        application: "Claude Code",
        windows: [makeWindow("session_5h", "5 小时", 20)],
        freshness: "stale",
        captured_at: "2026-11-30T12:00:00Z",
        error: "无法连接 Claude 用量接口（请求超时）",
        todo: null,
        plan: "Pro",
      },
    ]);
    const forced = makeQuota([{ ...initial.rows[0], error: null, freshness: "official" }]);
    const onQuota = vi.fn();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "refresh_official_quota") {
        return Promise.resolve(initial);
      }
      if (cmd === "refresh_official_quota_provider_force") {
        return Promise.resolve(forced);
      }
      return Promise.resolve(null);
    });

    render(<OfficialQuotaPanel data={initial} onQuota={onQuota} onError={vi.fn()} />);

    fireEvent.click(screen.getByRole("button", { name: "全部刷新" }));
    expect(await screen.findByText("1 个账号刷新失败或冷却中")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "强制重试失败项" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("refresh_official_quota_provider_force", {
        provider: "claude",
      });
      expect(onQuota).toHaveBeenCalledWith(forced);
      expect(screen.queryByText("1 个账号刷新失败或冷却中")).toBeNull();
    });
  });

  it("shows overview switch recommendation banner, last_switched_at, AI credits, and transient refresh feedback", async () => {
    const data = makeQuota([
      {
        provider: "acct:antigravity:1111111111111111",
        base_provider: "antigravity",
        account_label: "main@gmail.com",
        application: "Antigravity · main@gmail.com",
        windows: [makeWindow("gemini_5h", "Gemini · 5h", 92)],
        freshness: "official",
        captured_at: "2026-12-14T10:35:00Z",
        error: null,
        todo: null,
        plan: "Pro",
        is_active_local: true,
        last_switched_at: "2026-12-14T10:30:00Z",
        available_credits: 0,
      },
      {
        provider: "acct:antigravity:2222222222222222",
        base_provider: "antigravity",
        account_label: "backup@gmail.com",
        application: "Antigravity · backup@gmail.com",
        windows: [makeWindow("gemini_5h", "Gemini · 5h", 12)],
        freshness: "official",
        captured_at: "2026-12-14T10:35:00Z",
        error: null,
        todo: null,
        plan: "Pro",
        is_active_local: false,
        available_credits: 1200,
      },
    ]);
    const refreshedOk = makeQuota(data.rows);
    const refreshedFail = makeQuota([
      data.rows[0],
      { ...data.rows[1], error: "HTTP 502 Bad Gateway" },
    ]);
    const switched = makeQuota(
      data.rows.map((row) => ({
        ...row,
        is_active_local: row.provider === "acct:antigravity:2222222222222222",
      })),
    );
    const onQuota = vi.fn();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "switch_quota_account") {
        return Promise.resolve({
          switched_id: "acct:antigravity:2222222222222222",
          provider: "antigravity",
          account_name: "backup@gmail.com",
          target_path: "keychain://gemini/antigravity",
          previous_account_id: "acct:antigravity:1111111111111111",
          auto_saved_previous: false,
          backed_up_original: false,
          note: "已切换到 backup@gmail.com",
          panel: { accounts: [] },
          quota: switched,
        });
      }
      if (cmd === "refresh_official_quota_provider") {
        const provider = (args as { provider: string }).provider;
        return Promise.resolve(
          provider === "acct:antigravity:1111111111111111" ? refreshedOk : refreshedFail,
        );
      }
      return Promise.resolve(null);
    });

    render(<OfficialQuotaPanel data={data} onQuota={onQuota} onError={vi.fn()} />);

    // 推荐切换横幅与推荐卡片徽章
    const recommendRegion = screen.getByRole("region", { name: "推荐切换账号" });
    expect(recommendRegion.textContent).toContain("main@gmail.com");
    expect(recommendRegion.textContent).toContain("backup@gmail.com");
    const backupRow = document.querySelector<HTMLElement>(
      '[data-quota-provider="acct:antigravity:2222222222222222"]',
    )!;
    expect(backupRow.classList.contains("is-recommended")).toBe(true);
    expect(within(backupRow).getByText("推荐切换")).toBeTruthy();

    // 切换时间与可用 AI 积分
    const mainRow = document.querySelector<HTMLElement>(
      '[data-quota-provider="acct:antigravity:1111111111111111"]',
    )!;
    expect(within(mainRow).getByText(/^切换时间：/)).toBeTruthy();
    expect(within(mainRow).getByText("可用 AI 积分：0")).toBeTruthy();
    expect(within(backupRow).getByText("可用 AI 积分：1,200")).toBeTruthy();

    // 单行刷新完成后的短暂 ✓ / ✗ 视觉反馈
    const mainRefreshBtn = within(mainRow).getByRole("button", {
      name: "刷新 Antigravity · main@gmail.com 额度",
    });
    fireEvent.click(mainRefreshBtn);
    await waitFor(() => {
      expect(mainRefreshBtn.classList.contains("is-ok")).toBe(true);
    });

    const backupRefreshBtn = within(backupRow).getByRole("button", {
      name: "刷新 Antigravity · backup@gmail.com 额度",
    });
    fireEvent.click(backupRefreshBtn);
    await waitFor(() => {
      expect(backupRefreshBtn.classList.contains("is-fail")).toBe(true);
    });

    // 从推荐横幅一键切换
    fireEvent.click(within(recommendRegion).getByRole("button", { name: "切换 AGY" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("switch_quota_account", {
        id: "acct:antigravity:2222222222222222",
      });
      expect(onQuota).toHaveBeenCalledWith(switched);
    });
  });
});
