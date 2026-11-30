import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { OfficialQuotaDto, OfficialQuotaWindow } from "../types";
import { OfficialQuotaSettingsPanel } from "./OfficialQuotaSettingsPanel";
import { QuotaAccountPanel } from "./QuotaAccountPanel";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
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
    resets_at: null,
    used_amount: null,
    limit_amount: null,
    currency: null,
    exhaust: null,
  };
}

const SAMPLE_QUOTA: OfficialQuotaDto = {
  rows: [
    {
      provider: "acct:codex:1111111111111111",
      base_provider: "codex",
      account_label: "主力号",
      application: "Codex",
      windows: [makeWindow("session", "5 小时", 24), makeWindow("weekly", "7 天", 75)],
      freshness: "official",
      captured_at: "2026-11-29T12:00:00Z",
      error: null,
      todo: null,
      plan: "Plus",
      is_active_local: true,
    },
    {
      provider: "acct:codex:2222222222222222",
      base_provider: "codex",
      account_label: "工作号",
      application: "Codex",
      windows: [],
      freshness: "unavailable",
      captured_at: null,
      error: null,
      todo: "登录已失效，请在设置页重新授权或重新导入",
      plan: "Pro",
    },
    {
      provider: "claude",
      application: "Claude Code",
      windows: [makeWindow("session", "5 小时", 40)],
      freshness: "official",
      captured_at: "2026-11-29T12:00:00Z",
      error: null,
      todo: null,
      plan: null,
    },
    {
      provider: "custom:demo12",
      application: "中转站",
      windows: [],
      freshness: "official",
      captured_at: "2026-11-29T12:00:00Z",
      error: null,
      todo: null,
      plan: null,
    },
  ],
  alerts_enabled: true,
  stale_after_minutes: 30,
  undetected: ["grok"],
  hidden_providers: [],
};

const SAMPLE_ACCOUNTS = [
  {
    id: "acct:codex:1111111111111111",
    provider: "codex",
    name: "主力号",
    hint: "alice@example.com",
    source: "oauth",
    enabled: true,
  },
  {
    id: "acct:codex:2222222222222222",
    provider: "codex",
    name: "工作号",
    hint: "work@example.com",
    source: "oauth",
    enabled: true,
  },
];

describe("QuotaAccountPanel and OfficialQuotaSettingsPanel", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_quota_accounts") {
        return Promise.resolve({ accounts: SAMPLE_ACCOUNTS });
      }
      if (cmd === "get_official_quota_hook") {
        return Promise.resolve({
          settings_path: "~/.claude/settings.json",
          command: "mabiao",
          snippet: "{}",
          already_configured: true,
          conflict: false,
          conflict_command: null,
        });
      }
      if (cmd === "get_official_quota_config") {
        return Promise.resolve({
          alerts_enabled: true,
          hidden_providers: [],
          alert_thresholds: [80, 100],
          reset_reminder_hours: 12,
          reset_reminder_max_used_percent: 50,
        });
      }
      if (cmd === "get_official_quota") {
        return Promise.resolve(SAMPLE_QUOTA);
      }
      return Promise.resolve(null);
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("renders multi-column account quota cards with platform filter, search, and collapsible alert settings", async () => {
    render(
      <OfficialQuotaSettingsPanel
        quota={SAMPLE_QUOTA}
        onQuota={vi.fn()}
        onError={vi.fn()}
      />,
    );

    expect(await screen.findByText("主力号")).toBeTruthy();
    expect(screen.getByText("工作号")).toBeTruthy();
    expect(screen.getByText("已用 24%")).toBeTruthy();
    expect(screen.getByText("已用 75%")).toBeTruthy();
    expect(screen.getByText("暂无配额数据")).toBeTruthy();
    expect(screen.queryByText("中转站")).toBeNull();

    // 平台胶囊筛选到 Claude Code 后，点「+ 添加账号」应直接预选 Claude Code。
    fireEvent.click(screen.getByRole("tab", { name: /Claude Code/ }));
    expect(screen.queryByText("主力号")).toBeNull();
    expect(screen.getByText("已用 40%")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "+ 添加账号" }));
    expect(screen.getByRole("dialog", { name: "添加 Claude Code 额度账号" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "关闭添加额度账号" }));

    // 告警与 Hook 设置默认收起，点击后展开。
    expect(screen.queryByText("告警档位（%）")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /告警与 Hook/ }));
    expect(screen.getByText("告警档位（%）")).toBeTruthy();
  });

  it("imports pasted JSON credentials and explicit file path through the modal tabs", async () => {
    const onQuota = vi.fn();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_quota_accounts") {
        return Promise.resolve({ accounts: [] });
      }
      if (cmd === "import_quota_account_json") {
        return Promise.resolve({
          saved_id: "acct:codex:1111111111111111",
          enabled: true,
          panel: {
            accounts: [
              {
                id: "acct:codex:1111111111111111",
                provider: "codex",
                name: "二号机",
                hint: "bob@example.com",
                source: "local_snapshot",
                enabled: true,
              },
            ],
          },
        });
      }
      if (cmd === "pick_quota_credential_file") {
        return Promise.resolve("/tmp/codex-work/auth.json");
      }
      if (cmd === "import_quota_account_path") {
        return Promise.resolve({
          saved_id: "acct:codex:2222222222222222",
          enabled: true,
          panel: {
            accounts: [
              {
                id: "acct:codex:1111111111111111",
                provider: "codex",
                name: "二号机",
                hint: "bob@example.com",
                source: "local_snapshot",
                enabled: true,
              },
              {
                id: "acct:codex:2222222222222222",
                provider: "codex",
                name: "三号机",
                hint: "carol@example.com",
                source: "local_snapshot",
                enabled: true,
              },
            ],
          },
        });
      }
      if (cmd === "get_official_quota") {
        return Promise.resolve(SAMPLE_QUOTA);
      }
      return Promise.resolve(null);
    });

    render(<QuotaAccountPanel quota={null} onQuota={onQuota} />);

    fireEvent.click(screen.getByRole("button", { name: "+ 添加账号" }));
    fireEvent.click(screen.getByRole("radio", { name: "粘贴凭证" }));

    fireEvent.change(screen.getByLabelText("备注名称"), { target: { value: "二号机" } });
    fireEvent.change(screen.getByLabelText("凭证内容"), {
      target: { value: '{"tokens":{"access_token":"tok","account_id":"acct_bob"}}' },
    });
    fireEvent.click(screen.getByRole("button", { name: "导入凭证" }));

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("import_quota_account_json", {
        provider: "codex",
        content: '{"tokens":{"access_token":"tok","account_id":"acct_bob"}}',
        name: "二号机",
      });
    });
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });
    expect(screen.getByText("二号机")).toBeTruthy();

    fireEvent.click(screen.getAllByRole("button", { name: "+ 添加账号" })[0]);
    fireEvent.click(screen.getByRole("radio", { name: "本机 / 文件" }));
    fireEvent.change(screen.getByLabelText("备注名称"), { target: { value: "三号机" } });
    fireEvent.click(screen.getByRole("button", { name: "选择凭证文件导入…" }));

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("import_quota_account_path", {
        provider: "codex",
        path: "/tmp/codex-work/auth.json",
        name: "三号机",
      });
    });
    expect(screen.getByText("三号机")).toBeTruthy();
  });

  it("keeps Codex manual callback collapsed when loopback port is listening", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_quota_accounts") {
        return Promise.resolve({ accounts: [] });
      }
      if (cmd === "start_codex_pkce_login") {
        return Promise.resolve({
          session_id: "sess-1",
          authorize_url: "https://auth.openai.com/oauth/authorize?state=s1",
          redirect_uri: "http://localhost:1455/auth/callback",
          listening: true,
        });
      }
      if (cmd === "poll_codex_pkce_login") {
        return Promise.resolve({ status: "pending" });
      }
      return Promise.resolve(null);
    });

    render(<QuotaAccountPanel quota={null} onQuota={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "+ 添加账号" }));
    fireEvent.click(screen.getByRole("button", { name: "打开浏览器授权登录" }));

    const urlInput = await screen.findByLabelText("授权链接");
    expect((urlInput as HTMLInputElement).value).toContain("https://auth.openai.com/oauth/authorize");
    expect(screen.getByRole("button", { name: "复制链接（无痕窗口用）" })).toBeTruthy();

    const details = screen
      .getByText("浏览器没有自动跳回？手动粘贴回调链接")
      .closest("details");
    expect(details?.hasAttribute("open")).toBe(false);

    fireEvent.click(screen.getByRole("button", { name: "取消" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("cancel_codex_pkce_login", { sessionId: "sess-1" });
    });
  });

  it("keeps Codex PKCE polling alive after a retryable manual callback failure", async () => {
    vi.useFakeTimers();
    try {
      let pollCount = 0;
      const callbackDeferred = deferred<unknown>();
      invokeMock.mockImplementation((cmd: string) => {
        if (cmd === "list_quota_accounts") {
          return Promise.resolve({ accounts: [] });
        }
        if (cmd === "start_codex_pkce_login") {
          return Promise.resolve({
            session_id: "sess-retry",
            authorize_url: "https://auth.openai.com/oauth/authorize?state=s1",
            redirect_uri: "http://localhost:1455/auth/callback",
            listening: true,
          });
        }
        if (cmd === "submit_codex_pkce_callback") {
          return callbackDeferred.promise;
        }
        if (cmd === "poll_codex_pkce_login") {
          pollCount += 1;
          if (pollCount === 1) {
            return Promise.resolve({
              status: "authorized",
              saved: {
                saved_id: "acct:codex:1111111111111111",
                enabled: true,
                panel: { accounts: [SAMPLE_ACCOUNTS[0]] },
              },
            });
          }
          return Promise.resolve({ status: "pending" });
        }
        if (cmd === "get_official_quota") {
          return Promise.resolve(SAMPLE_QUOTA);
        }
        return Promise.resolve(null);
      });

      render(<QuotaAccountPanel quota={null} onQuota={vi.fn()} />);
      fireEvent.click(screen.getByRole("button", { name: "+ 添加账号" }));
      fireEvent.click(screen.getByRole("button", { name: "打开浏览器授权登录" }));

      await vi.waitFor(() => {
        expect(screen.getByLabelText("授权链接")).toBeTruthy();
      });

      // 手动提交回调在途期间，1 秒轮询应跳过本拍而不是永久退出循环。
      fireEvent.change(screen.getByLabelText("回调链接"), {
        target: { value: "http://localhost:1455/auth/callback?broken=1" },
      });
      fireEvent.click(screen.getByRole("button", { name: "使用回调链接" }));

      await vi.advanceTimersByTimeAsync(1200);
      expect(pollCount).toBe(0);

      callbackDeferred.reject("回调链接里没有授权码，没有保存额度账号");
      await vi.waitFor(() => {
        expect(screen.getByText("回调链接里没有授权码，没有保存额度账号")).toBeTruthy();
      });

      // 下一拍轮询继续运行并拾取浏览器回调授权成功。
      await vi.advanceTimersByTimeAsync(1200);
      await vi.waitFor(() => {
        expect(pollCount).toBe(1);
        expect(screen.queryByRole("dialog")).toBeNull();
      });
    } finally {
      vi.useRealTimers();
    }
  });

  it("does not close a newly opened dialog when an unmounted import resolves, and ignores backdrop click during manual Codex OAuth", async () => {
    const importDeferred = deferred<unknown>();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_quota_accounts") {
        return Promise.resolve({ accounts: [] });
      }
      if (cmd === "import_quota_account_json") {
        return importDeferred.promise;
      }
      if (cmd === "start_codex_pkce_login") {
        return Promise.resolve({
          session_id: "sess-manual",
          authorize_url: "https://auth.openai.com/oauth/authorize?state=s2",
          redirect_uri: "http://localhost:1455/auth/callback",
          listening: false,
          paste_hint: "本地端口被占用，请粘贴回调链接",
        });
      }
      if (cmd === "get_official_quota") {
        return Promise.resolve(SAMPLE_QUOTA);
      }
      return Promise.resolve(null);
    });

    render(<QuotaAccountPanel quota={null} onQuota={vi.fn()} />);

    // 发起在途导入后立即关闭弹窗，再打开新弹窗；旧请求返回不应关掉新弹窗。
    fireEvent.click(screen.getByRole("button", { name: "+ 添加账号" }));
    fireEvent.click(screen.getByRole("radio", { name: "粘贴凭证" }));
    fireEvent.change(screen.getByLabelText("凭证内容"), {
      target: { value: '{"tokens":{"access_token":"tok"}}' },
    });
    fireEvent.click(screen.getByRole("button", { name: "导入凭证" }));
    fireEvent.click(screen.getByRole("button", { name: "关闭添加额度账号" }));
    expect(screen.queryByRole("dialog")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "+ 添加账号" }));
    expect(screen.getByRole("dialog")).toBeTruthy();

    importDeferred.resolve({
      saved_id: "acct:codex:1111111111111111",
      enabled: true,
      panel: { accounts: [SAMPLE_ACCOUNTS[0]] },
    });
    await waitFor(() => {
      expect(screen.getByText("主力号")).toBeTruthy();
    });
    expect(screen.getByRole("dialog")).toBeTruthy();

    // 手动粘贴态（listening=false）下点击遮罩不应意外取消授权。
    fireEvent.click(screen.getByRole("button", { name: "打开浏览器授权登录" }));
    await screen.findByText("本地端口被占用，请粘贴回调链接");
    const backdrop = screen.getByRole("dialog").parentElement!;
    fireEvent.click(backdrop);
    expect(screen.getByRole("dialog")).toBeTruthy();
    expect(invokeMock).not.toHaveBeenCalledWith("cancel_codex_pkce_login", expect.anything());
  });

  it("tracks per-card refresh busy state independently for concurrent card refreshes", async () => {
    const resolvers = new Map<string, (value: OfficialQuotaDto) => void>();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "list_quota_accounts") {
        return Promise.resolve({ accounts: SAMPLE_ACCOUNTS });
      }
      if (cmd === "refresh_official_quota_provider_force") {
        const provider = (args as { provider: string }).provider;
        return new Promise<OfficialQuotaDto>((resolve) => {
          resolvers.set(provider, resolve);
        });
      }
      return Promise.resolve(null);
    });

    render(<QuotaAccountPanel quota={SAMPLE_QUOTA} onQuota={vi.fn()} />);

    const refreshPrimary = await screen.findByRole("button", { name: "刷新 主力号 额度" });
    const refreshWork = screen.getByRole("button", { name: "刷新 工作号 额度" });

    fireEvent.click(refreshPrimary);
    fireEvent.click(refreshWork);

    expect(refreshPrimary.classList.contains("is-busy")).toBe(true);
    expect(refreshWork.classList.contains("is-busy")).toBe(true);

    // 主力号先返回时，工作号必须继续保持刷新中状态。
    resolvers.get("acct:codex:1111111111111111")?.(SAMPLE_QUOTA);
    await waitFor(() => {
      expect(refreshPrimary.classList.contains("is-busy")).toBe(false);
    });
    expect(refreshWork.classList.contains("is-busy")).toBe(true);

    resolvers.get("acct:codex:2222222222222222")?.(SAMPLE_QUOTA);
    await waitFor(() => {
      expect(refreshWork.classList.contains("is-busy")).toBe(false);
    });
  });

  it("binds pick_directory result to the target profile_dir account when editing", async () => {
    const dirDeferred = deferred<string | null>();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_quota_accounts") {
        return Promise.resolve({
          accounts: [
            {
              id: "acct:codex:3333333333333333",
              provider: "codex",
              name: "隔离号 A",
              hint: "dir-a",
              source: "profile_dir",
              profile_dir: "/tmp/codex-a",
              enabled: true,
            },
            {
              id: "acct:codex:4444444444444444",
              provider: "codex",
              name: "隔离号 B",
              hint: "dir-b",
              source: "profile_dir",
              profile_dir: "/tmp/codex-b",
              enabled: true,
            },
          ],
        });
      }
      if (cmd === "pick_directory") {
        return dirDeferred.promise;
      }
      return Promise.resolve(null);
    });

    render(<QuotaAccountPanel quota={null} onQuota={vi.fn()} />);

    const editButtons = await screen.findAllByRole("button", { name: "编辑目录" });
    fireEvent.click(editButtons[0]);
    fireEvent.click(screen.getByRole("button", { name: "选择目录…" }));

    // 目录选择在途时，其它编辑按钮与保存按钮均保持禁用，防止切换账号导致写串。
    expect((editButtons[1] as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "保存" }).disabled).toBe(true);

    dirDeferred.resolve("/tmp/codex-a-next");
    await waitFor(() => {
      expect(screen.getByLabelText<HTMLInputElement>("配置目录「隔离号 A」").value).toBe(
        "/tmp/codex-a-next",
      );
    });
  });

  it("highlights card refresh errors with alert role and recovery import button for non-oauth providers", async () => {
    const quotaWithCursorError: OfficialQuotaDto = {
      ...SAMPLE_QUOTA,
      rows: [
        {
          provider: "cursor",
          application: "Cursor",
          windows: [makeWindow("billing_cycle", "总量", 73)],
          freshness: "stale",
          captured_at: "2026-11-03T08:02:53Z",
          error: "本机 Cursor 已加密存储登录态，请先运行 cursor-agent login，或在设置页粘贴 Cursor 会话令牌",
          todo: null,
          plan: "Ultra",
        },
      ],
    };
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_quota_accounts") {
        return Promise.resolve({ accounts: [] });
      }
      return Promise.resolve(null);
    });

    render(<QuotaAccountPanel quota={quotaWithCursorError} onQuota={vi.fn()} />);

    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("本机 Cursor 已加密存储登录态");
    const importBtn = screen.getByRole("button", { name: "导入凭证" });
    fireEvent.click(importBtn);
    expect(screen.getByRole("dialog", { name: "添加 Cursor 额度账号" })).toBeTruthy();
  });

  it("shows switch recommendation banner when current account is tight and supports one-click switch + undo", async () => {
    const tightQuota: OfficialQuotaDto = {
      ...SAMPLE_QUOTA,
      rows: [
        {
          provider: "acct:codex:main",
          base_provider: "codex",
          account_label: "主力号",
          application: "Codex",
          windows: [makeWindow("session_5h", "5 小时", 92)],
          freshness: "official",
          captured_at: "2026-11-30T05:00:00Z",
          error: null,
          todo: null,
          plan: "Plus",
          is_active_local: true,
        },
        {
          provider: "acct:codex:backup",
          base_provider: "codex",
          account_label: "备用号",
          application: "Codex",
          windows: [makeWindow("session_5h", "5 小时", 14)],
          freshness: "official",
          captured_at: "2026-11-30T05:00:00Z",
          error: null,
          todo: null,
          plan: "Plus",
          is_active_local: false,
        },
      ],
    };
    const accounts = [
      {
        id: "acct:codex:main",
        provider: "codex",
        name: "主力号",
        hint: "main@example.com",
        source: "oauth",
        enabled: true,
      },
      {
        id: "acct:codex:backup",
        provider: "codex",
        name: "备用号",
        hint: "backup@example.com",
        source: "oauth",
        enabled: true,
      },
    ];
    const switchedQuota: OfficialQuotaDto = {
      ...tightQuota,
      rows: tightQuota.rows.map((row) => ({
        ...row,
        is_active_local: row.provider === "acct:codex:backup",
      })),
    };
    const onQuota = vi.fn();
    invokeMock.mockImplementation((cmd: string, args?: unknown) => {
      if (cmd === "list_quota_accounts") {
        return Promise.resolve({ accounts });
      }
      if (cmd === "switch_quota_account") {
        const record = args && typeof args === "object" ? (args as Record<string, unknown>) : null;
        const id = typeof record?.id === "string" ? record.id : "";
        const backToMain = id === "acct:codex:main";
        return Promise.resolve({
          switched_id: id,
          provider: "codex",
          account_name: backToMain ? "主力号" : "备用号",
          target_path: "/tmp/.codex/auth.json",
          previous_account_id: backToMain ? "acct:codex:backup" : "acct:codex:main",
          auto_saved_previous: false,
          backed_up_original: true,
          note: backToMain
            ? "已将 Codex 切换到「主力号」；原凭证文件已按 ADR 0010 备份"
            : "已将 Codex 切换到「备用号」；原凭证文件已按 ADR 0010 备份",
          panel: { accounts },
          quota: backToMain ? tightQuota : switchedQuota,
        });
      }
      return Promise.resolve(null);
    });

    render(<QuotaAccountPanel quota={tightQuota} onQuota={onQuota} />);

    // 推荐切号横幅出现，用户手动点击后触发 switch_quota_account。
    const recommendRegion = await screen.findByRole("region", { name: "推荐切换账号" });
    expect(recommendRegion.textContent).toContain("剩余 8%");
    expect(recommendRegion.textContent).toContain("备用号");

    const switchButtons = screen.getAllByRole("button", { name: "设为当前" });
    fireEvent.click(switchButtons[0]);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("switch_quota_account", {
        id: "acct:codex:backup",
      });
    });
    expect(onQuota).toHaveBeenCalledWith(switchedQuota);

    // 切换成功后显示带「切回上一个」撤销入口的状态横幅。
    const status = await screen.findByRole("status");
    expect(status.textContent).toContain("已将 Codex 切换到「备用号」");
    fireEvent.click(screen.getByRole("button", { name: "切回上一个" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("switch_quota_account", {
        id: "acct:codex:main",
      });
    });
  });

  it("supports sorting cards and launching isolated IDE instances on profile_dir cards", async () => {
    const accounts = [
      {
        id: "acct:antigravity:iso",
        provider: "antigravity",
        name: "AG 隔离实例",
        hint: "ag@example.com",
        source: "profile_dir",
        profile_dir: "/tmp/ag-profile",
        enabled: true,
      },
    ];
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_quota_accounts") {
        return Promise.resolve({ accounts });
      }
      if (cmd === "launch_quota_account_instance") {
        return Promise.resolve("已启动 Antigravity 隔离实例（AG 隔离实例）");
      }
      return Promise.resolve(null);
    });

    render(<QuotaAccountPanel quota={null} onQuota={vi.fn()} />);

    const sortSelect = await screen.findByLabelText<HTMLSelectElement>("排序方式");
    fireEvent.change(sortSelect, { target: { value: "headroom_desc" } });
    expect(sortSelect.value).toBe("headroom_desc");

    fireEvent.click(screen.getByRole("button", { name: "启动实例" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("launch_quota_account_instance", {
        id: "acct:antigravity:iso",
      });
    });
    expect((await screen.findByRole("status")).textContent).toContain("已启动 Antigravity 隔离实例");
  });

  it("supports Antigravity Google browser OAuth login and AGY keychain switch action", async () => {
    const accounts = [
      {
        id: "acct:antigravity:oauth-1",
        provider: "antigravity",
        name: "AGY 备用",
        hint: "alt@gmail.com",
        source: "oauth",
        enabled: true,
      },
    ];
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_quota_accounts") {
        return Promise.resolve({ accounts });
      }
      if (cmd === "start_antigravity_oauth_login") {
        return Promise.resolve({
          session_id: "ag-session-1",
          authorize_url: "https://accounts.google.com/o/oauth2/v2/auth?state=s1",
          redirect_uri: "http://127.0.0.1:51121/oauth-callback",
          listening: false,
          paste_hint: "请粘贴回调链接",
        });
      }
      if (cmd === "open_antigravity_oauth_login" || cmd === "cancel_antigravity_oauth_login") {
        return Promise.resolve(null);
      }
      if (cmd === "switch_quota_account") {
        return Promise.resolve({
          switched_id: "acct:antigravity:oauth-1",
          provider: "antigravity",
          account_name: "AGY 备用",
          target_path: "keychain://gemini/antigravity",
          previous_account_id: null,
          auto_saved_previous: false,
          backed_up_original: false,
          note: "已将 AGY / Antigravity 钥匙串切换到「AGY 备用」（未改动桌面端 state.vscdb）",
          panel: { accounts },
          quota: SAMPLE_QUOTA,
        });
      }
      return Promise.resolve(null);
    });

    render(<QuotaAccountPanel quota={null} onQuota={vi.fn()} />);

    // 卡片上直接展示「切换 AGY」按钮。
    const switchBtn = await screen.findByRole("button", { name: "切换 AGY" });
    fireEvent.click(switchBtn);
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("switch_quota_account", {
        id: "acct:antigravity:oauth-1",
      });
    });
    expect((await screen.findByRole("status")).textContent).toContain("AGY / Antigravity 钥匙串");

    // 打开添加弹窗并切到 Antigravity，默认展示 Google 浏览器授权入口。
    fireEvent.click(screen.getAllByRole("button", { name: "+ 添加账号" })[0]);
    const dialog = screen.getByRole("dialog");
    fireEvent.click(within(dialog).getByRole("radio", { name: "Antigravity" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "打开 Google 浏览器授权" }));

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("start_antigravity_oauth_login", undefined);
      expect(invokeMock).toHaveBeenCalledWith("open_antigravity_oauth_login", {
        sessionId: "ag-session-1",
      });
    });
    expect(within(dialog).getByLabelText<HTMLInputElement>("授权链接").value).toContain(
      "accounts.google.com",
    );
    fireEvent.click(within(dialog).getByRole("button", { name: "取消" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("cancel_antigravity_oauth_login", {
        sessionId: "ag-session-1",
      });
    });
  });
});
