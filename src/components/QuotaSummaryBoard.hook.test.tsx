import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { OfficialQuotaDto, OfficialQuotaRow, OfficialQuotaWindow } from "../types";
import { QuotaAccountPanel } from "./QuotaAccountPanel";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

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

function makeRow(
  partial: Pick<OfficialQuotaRow, "provider" | "application" | "freshness"> &
    Partial<OfficialQuotaRow>,
): OfficialQuotaRow {
  return {
    windows: [],
    captured_at: partial.freshness === "unavailable" ? null : "2026-11-30T12:00:00Z",
    error: null,
    todo: null,
    plan: null,
    ...partial,
  };
}

function makeQuota(rows: OfficialQuotaRow[], displayMode?: "used" | "remaining"): OfficialQuotaDto {
  return {
    rows,
    alerts_enabled: true,
    stale_after_minutes: 10,
    undetected: [],
    hidden_providers: [],
    ...(displayMode ? { display_mode: displayMode } : {}),
  };
}

const BOARD_ACCOUNTS = [
  {
    id: "acct:codex:1111111111111111",
    provider: "codex",
    name: "工作号",
    hint: "",
    source: "oauth" as const,
    enabled: true,
  },
  {
    id: "acct:codex:2222222222222222",
    provider: "codex",
    name: "失效号",
    hint: "",
    source: "oauth" as const,
    enabled: true,
  },
  {
    id: "acct:codex:3333333333333333",
    provider: "codex",
    name: "待办号",
    hint: "",
    source: "oauth" as const,
    enabled: true,
  },
  {
    id: "custom:aaaaaa",
    provider: "custom:aaaaaa",
    name: "中转甲",
    hint: "",
    source: "oauth" as const,
    enabled: true,
  },
];

function boardRows(staleWork = false): OfficialQuotaRow[] {
  return [
    makeRow({
      provider: "codex",
      application: "Codex",
      account_label: "本机号",
      is_active_local: true,
      freshness: "official",
      windows: [makeWindow("session_5h", "5 小时", 80), makeWindow("weekly", "7 天", 10)],
    }),
    makeRow({
      provider: "acct:codex:1111111111111111",
      base_provider: "codex",
      account_label: "工作号",
      application: "Codex",
      freshness: staleWork ? "stale" : "official",
      windows: [makeWindow("session_5h", "5 小时", 40), makeWindow("weekly", "7 天", 96)],
    }),
    makeRow({
      provider: "acct:codex:2222222222222222",
      base_provider: "codex",
      account_label: "失效号",
      application: "Codex",
      freshness: "unavailable",
      windows: [makeWindow("session_5h", "5 小时", 99)],
    }),
    makeRow({
      provider: "acct:codex:3333333333333333",
      base_provider: "codex",
      account_label: "待办号",
      application: "Codex",
      freshness: "official",
      todo: "未配置密钥，请在设置页重新填写",
      windows: [makeWindow("session_5h", "5 小时", 5)],
    }),
    makeRow({
      provider: "claude",
      application: "Claude Code",
      freshness: "official",
      windows: [makeWindow("session_5h", "5 小时", 20)],
    }),
    makeRow({
      provider: "custom:aaaaaa",
      application: "中转甲",
      freshness: "official",
      windows: [makeWindow("billing_cycle", "账单", 50)],
    }),
    makeRow({
      provider: "custom:bbbbbb",
      application: "中转乙",
      freshness: "official",
      windows: [makeWindow("billing_cycle", "账单", 60)],
    }),
  ];
}

describe("multi-account board summary", () => {
  afterEach(() => {
    cleanup();
    localStorage.clear();
  });

  it("summarizes the unmanaged local login with saved accounts and skips customs and thin groups", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_quota_accounts") return Promise.resolve({ accounts: BOARD_ACCOUNTS });
      return Promise.resolve(null);
    });

    render(
      <QuotaAccountPanel
        quota={makeQuota(boardRows(true), "remaining")}
        onQuota={() => undefined}
      />,
    );

    expect(await screen.findByText("已汇总 2 / 4 账号")).toBeTruthy();
    expect(screen.getAllByText(/^已汇总 /)).toHaveLength(1);
    expect(screen.queryByText("中转甲")).toBeNull();
    expect(screen.queryByText("中转乙")).toBeNull();
    const summary = document.querySelector("[data-quota-summary='codex']");
    expect(summary).toBeTruthy();
    const grid = document.querySelector(".quota-card-grid");
    const summaryAt = grid?.innerHTML.indexOf('data-quota-summary="codex"') ?? -1;
    const localAt = grid?.innerHTML.indexOf("本机号") ?? -1;
    const claudeAt = grid?.innerHTML.indexOf("Claude Code") ?? -1;
    expect(summaryAt).toBeGreaterThanOrEqual(0);
    expect(summaryAt).toBeLessThan(localAt);
    expect(localAt).toBeLessThan(claudeAt);

    const session = summary?.querySelector("[data-window-kind='session_5h']");
    const segments = [...(session?.querySelectorAll(".quota-summary-segment") ?? [])];
    expect(segments).toHaveLength(2);
    expect(segments[0]?.getAttribute("title")).toContain("本机号");
    expect(segments[0]?.querySelector(".quota-summary-pct")?.textContent).toBe("剩 20%");
    expect(segments[0]?.querySelector<HTMLElement>("i")?.style.width).toBe("20%");
    expect(segments[0]?.querySelector("i")?.classList.contains("tone-warn")).toBe(true);
    expect(segments[0]?.classList.contains("is-stale")).toBe(false);
    expect(segments[1]?.getAttribute("title")).toContain("工作号");
    expect(segments[1]?.querySelector(".quota-summary-pct")?.textContent).toBe("剩 60%");
    expect(segments[1]?.querySelector<HTMLElement>("i")?.style.width).toBe("60%");
    expect(segments[1]?.querySelector("i")?.classList.contains("tone-ok")).toBe(true);
    expect(segments[1]?.classList.contains("is-stale")).toBe(true);
    const titles = segments.map((segment) => segment.getAttribute("title") ?? "").join("\n");
    expect(titles).not.toContain("失效号");
    expect(titles).not.toContain("待办号");
  });

  it("does not summarize a single effective account", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_quota_accounts") return Promise.resolve({ accounts: [] });
      return Promise.resolve(null);
    });
    render(
      <QuotaAccountPanel
        quota={makeQuota([
          makeRow({
            provider: "claude",
            application: "Claude Code",
            freshness: "official",
            windows: [makeWindow("session_5h", "5 小时", 20)],
          }),
        ])}
        onQuota={() => undefined}
      />,
    );
    expect(await screen.findByText("已用 20%")).toBeTruthy();
    expect(screen.queryByText(/^已汇总 /)).toBeNull();
  });

  it("persists board collapse separately from the home summary", async () => {
    localStorage.clear();
    invokeMock.mockReset();
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "list_quota_accounts") {
        return Promise.resolve({ accounts: [BOARD_ACCOUNTS[0]] });
      }
      return Promise.resolve(null);
    });
    const quota = makeQuota(boardRows().slice(0, 2));
    const { unmount } = render(<QuotaAccountPanel quota={quota} onQuota={() => undefined} />);
    expect(await screen.findByText("已汇总 2 / 2 账号")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "收起多账号汇总" }));
    expect(localStorage.getItem("mabiao:overview-section:quota-summary:board:codex")).toBe("0");
    expect(localStorage.getItem("mabiao:overview-section:quota-summary:home:codex")).toBeNull();
    unmount();
    render(<QuotaAccountPanel quota={quota} onQuota={() => undefined} />);
    expect(await screen.findByText("已汇总 2 / 2 账号")).toBeTruthy();
    expect(document.querySelector("[data-quota-summary='codex'] [data-window-kind]")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "展开多账号汇总" }));
    expect(localStorage.getItem("mabiao:overview-section:quota-summary:board:codex")).toBe("1");
    expect(
      document.querySelector("[data-quota-summary='codex'] [data-window-kind='session_5h']"),
    ).toBeTruthy();
  });
});
