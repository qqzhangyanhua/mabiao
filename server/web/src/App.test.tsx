import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import type { AccountView, BehaviorReport, CoverageView, SummaryResponse, UsageComposition } from "./api/types";

const EMPTY_COMPOSITION: UsageComposition = {
  totals: { input: 0, output: 0, cache_read: 0, cache_creation: 0, reasoning: 0 },
  by_model: [],
  by_source: [],
  by_project: [],
  unpriced_models: [],
};

const EMPTY_BEHAVIOR: BehaviorReport = {
  tool_calls: 0,
  tool_failures: 0,
  other_errors: 0,
  failure_rate: null,
  tools: [],
  tools_truncated: false,
};

const EMPTY_SUMMARY: SummaryResponse = {
  totals: {
    record_count: 3,
    total_tokens: 5000,
    cost_snapshot_total: 9,
    unified_cost_total: 0.01,
    unified_unpriced_count: 1,
  },
  by_day: [],
  by_account: [],
  by_source: [],
  by_model: [],
  by_project: [],
};

const ACCOUNTS: AccountView[] = [
  { id: 1, account: "root", role: "admin", active: true, created_at: "", deactivated_at: null },
  { id: 2, account: "alice", role: "member", active: true, created_at: "", deactivated_at: null },
  { id: 3, account: "carol", role: "member", active: true, created_at: "", deactivated_at: null },
];

const TODAY = new Date().toISOString().slice(0, 10);

const COVERAGE: CoverageView[] = [
  {
    account_id: 1,
    account: "root",
    active: true,
    device_count: 0,
    last_push_at: null,
    covered_through: null,
  },
  {
    account_id: 2,
    account: "alice",
    active: true,
    device_count: 1,
    last_push_at: "2026-03-01T10:00:00Z",
    covered_through: TODAY,
  },
  {
    account_id: 3,
    account: "carol",
    active: true,
    device_count: 1,
    last_push_at: "2026-01-02T10:00:00Z",
    covered_through: "2026-01-01",
  },
];

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

/** 按路径回桩；记录下所有请求，供断言「发了什么」。 */
function stubServer(role: "admin" | "member", withPrice = false) {
  const requests: string[] = [];
  const me = role === "admin" ? ACCOUNTS[0] : ACCOUNTS[1];
  vi.stubGlobal(
    "fetch",
    vi.fn((input: RequestInfo | URL, init?: RequestInit) => {
      const url =
        typeof input === "string" ? input : input instanceof URL ? input.pathname : input.url;
      requests.push(`${init?.method ?? "GET"} ${url}`);
      if (url === "/api/v1/login") {
        const body = JSON.parse(init?.body as string) as { password: string };
        return Promise.resolve(
          body.password === "good"
            ? json(200, { token: "tok", expires_at: "", role, account: me?.account })
            : json(401, { code: "invalid_credentials", message: "账号或密码错误" }),
        );
      }
      if (url === "/api/v1/logout") return Promise.resolve(new Response(null, { status: 204 }));
      if (url === "/api/v1/me") return Promise.resolve(json(200, me));
      if (url.startsWith("/api/v1/usage/composition"))
        return Promise.resolve(json(200, EMPTY_COMPOSITION));
      if (url.startsWith("/api/v1/usage/summary")) return Promise.resolve(json(200, EMPTY_SUMMARY));
      if (url.startsWith("/api/v1/usage"))
        return Promise.resolve(json(200, { records: [], totals: EMPTY_SUMMARY.totals }));
      if (url.startsWith("/api/v1/sessions/noise")) return Promise.resolve(json(200, []));
      if (url.startsWith("/api/v1/sessions/export"))
        return Promise.resolve(json(200, { sessions: [], total: 0 }));
      if (url.startsWith("/api/v1/sessions/behavior"))
        return Promise.resolve(json(200, EMPTY_BEHAVIOR));
      if (url.startsWith("/api/v1/sessions"))
        return Promise.resolve(json(200, { sessions: [], total: 0 }));
      if (/\/api\/v1\/accounts\/\d+\/devices$/.test(url)) return Promise.resolve(json(200, []));
      if (url.startsWith("/api/v1/work-timeline"))
        return Promise.resolve(
          json(200, {
            days: [],
            segment_count: 0,
            total_tokens: 0,
            cost_snapshot: 0,
            unified_cost: 0,
            truncated: false,
          }),
        );
      if (url.startsWith("/api/v1/admin/budgets")) return Promise.resolve(json(200, []));
      if (url.startsWith("/api/v1/admin/alerts")) return Promise.resolve(json(200, []));
      if (url === "/api/v1/admin/accounts") return Promise.resolve(json(200, ACCOUNTS));
      if (url === "/api/v1/admin/coverage") return Promise.resolve(json(200, COVERAGE));
      if (url === "/api/v1/admin/accounts/3/deactivate")
        return Promise.resolve(json(200, { ...ACCOUNTS[2], active: false }));
      if (url === "/api/v1/admin/pricing/prices/7")
        return Promise.resolve(json(200, { recomputed: 4 }));
      if (url === "/api/v1/admin/pricing")
        return Promise.resolve(
          json(200, {
            prices: withPrice
              ? [
                  {
                    id: 7,
                    model: "gpt-x",
                    provider: null,
                    input: 0.000001,
                    output: 0.000002,
                    cache_read: 0,
                    cache_creation: 0,
                    updated_at: "2026-03-01T10:00:00Z",
                  },
                ]
              : [],
            snapshot: { as_of: "2026-03-01", source: "litellm", count: 12 },
          }),
        );
      return Promise.resolve(json(404, { code: "not_found", message: "没有这个接口" }));
    }),
  );
  return requests;
}

function signIn(password = "good") {
  fireEvent.change(screen.getByLabelText("账号"), { target: { value: "someone" } });
  fireEvent.change(screen.getByLabelText("密码"), { target: { value: password } });
  fireEvent.click(screen.getByRole("button", { name: "登录" }));
}

beforeEach(() => {
  sessionStorage.clear();
  window.location.hash = "";
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe("登录", () => {
  it("shows the server's message when the password is wrong and stays on the login page", async () => {
    stubServer("admin");
    render(<App />);
    signIn("bad");
    expect((await screen.findByRole("alert")).textContent).toBe("账号或密码错误");
    expect(screen.queryByText("退出")).toBeNull();
    expect(sessionStorage.getItem("mabiao.token")).toBeNull();
  });

  it("an admin lands on the team overview with admin navigation", async () => {
    const requests = stubServer("admin");
    render(<App />);
    signIn();
    expect(await screen.findByRole("heading", { name: "团队总览" })).toBeTruthy();
    expect(screen.getByRole("link", { name: "成员" })).toBeTruthy();
    expect(screen.getByRole("link", { name: "工作时间线" })).toBeTruthy();
    expect(screen.getByRole("link", { name: "全部会话" })).toBeTruthy();
    expect(screen.getByRole("link", { name: "预算告警" })).toBeTruthy();
    expect(
      requests.some((r) => r.startsWith("GET /api/v1/usage/summary?") && !r.includes("account_id")),
    ).toBe(true);
    expect(await screen.findByText("1 条未计入")).toBeTruthy();
  });

  it("a member lands on their own page and sees no team navigation", async () => {
    const requests = stubServer("member");
    render(<App />);
    signIn();
    expect(await screen.findByRole("heading", { name: /alice/ })).toBeTruthy();
    expect(screen.queryByRole("link", { name: "团队总览" })).toBeNull();
    expect(screen.queryByRole("link", { name: "成员" })).toBeNull();
    expect(screen.queryByRole("link", { name: "预算告警" })).toBeNull();
    expect(screen.getByRole("link", { name: "工作时间线" })).toBeTruthy();
    expect(screen.getByRole("link", { name: "全部会话" })).toBeTruthy();
    expect(requests.some((r) => r.includes("/usage/summary") && r.includes("account_id=2"))).toBe(
      true,
    );
  });

  it("a member who types the admin URL is sent back to their own page", async () => {
    const requests = stubServer("member");
    window.location.hash = "#/members";
    render(<App />);
    signIn();
    expect(await screen.findByRole("heading", { name: /alice/ })).toBeTruthy();
    expect(requests.some((r) => r.includes("/admin/"))).toBe(false);
  });

  it("keeps the date range in the hash when the admin changes it and switches pages", async () => {
    stubServer("admin");
    render(<App />);
    signIn();
    await screen.findByRole("heading", { name: "团队总览" });
    fireEvent.click(screen.getByRole("radio", { name: "近 7 天" }));
    await waitFor(() => expect(window.location.hash).toContain("range=7d"));
    fireEvent.click(screen.getByRole("link", { name: "成员" }));
    await waitFor(() => expect(window.location.hash).toMatch(/^#\/members\?range=7d/));
    expect(await screen.findByRole("heading", { name: "成员" })).toBeTruthy();
  });

  it("lets a member search their own sessions", async () => {
    const requests = stubServer("member");
    window.location.hash = "#/sessions";
    render(<App />);
    signIn();
    expect(await screen.findByRole("heading", { name: "全部会话" })).toBeTruthy();
    fireEvent.change(screen.getByLabelText("关键词"), { target: { value: "适配器" } });
    fireEvent.click(screen.getByRole("button", { name: "检索" }));
    await waitFor(() => expect(requests.some((r) => r.includes("q="))).toBe(true));
    expect(requests.some((r) => r.includes("/admin/"))).toBe(false);
  });

  it("lets an admin open budget alerts", async () => {
    const requests = stubServer("admin");
    window.location.hash = "#/alerts";
    render(<App />);
    signIn();
    expect(await screen.findByRole("heading", { name: "预算告警" })).toBeTruthy();
    expect(requests.some((r) => r.startsWith("GET /api/v1/admin/budgets"))).toBe(true);
    expect(screen.getByRole("button", { name: "测试发送" })).toBeTruthy();
  });

  it("sends a member away from budget alerts", async () => {
    const requests = stubServer("member");
    window.location.hash = "#/alerts";
    render(<App />);
    signIn();
    expect(await screen.findByRole("heading", { name: /alice/ })).toBeTruthy();
    expect(requests.some((r) => r.includes("/admin/"))).toBe(false);
  });

  it("lets an admin open the work timeline", async () => {
    const requests = stubServer("admin");
    window.location.hash = "#/timeline";
    render(<App />);
    signIn();
    expect(await screen.findByRole("heading", { name: "工作时间线" })).toBeTruthy();
    expect(await screen.findByText(/没有与区间重叠的会话/)).toBeTruthy();
    expect(
      requests.some((r) => r.startsWith("GET /api/v1/work-timeline?") && !r.includes("account_id")),
    ).toBe(true);
  });

  it("lets a member open the work timeline scoped to themselves", async () => {
    const requests = stubServer("member");
    window.location.hash = "#/timeline";
    render(<App />);
    signIn();
    expect(await screen.findByRole("heading", { name: "工作时间线" })).toBeTruthy();
    expect(await screen.findByText(/没有与区间重叠的会话/)).toBeTruthy();
    expect(requests.some((r) => r.includes("/work-timeline") && r.includes("account_id=2"))).toBe(
      true,
    );
    expect(requests.some((r) => r.includes("/admin/"))).toBe(false);
  });

  it("lets an admin open the team price table", async () => {
    stubServer("admin");
    window.location.hash = "#/pricing";
    render(<App />);
    signIn();
    expect(await screen.findByRole("heading", { name: "团队价目" })).toBeTruthy();
    expect(await screen.findByText(/还没有团队价目/)).toBeTruthy();
    expect(screen.getByRole("link", { name: "价目" })).toBeTruthy();
  });

  it("prefills the model from the hash and shows prices per million tokens", async () => {
    stubServer("admin", true);
    window.location.hash = "#/pricing?model=missing-model";
    render(<App />);
    signIn();
    const model = await screen.findByLabelText<HTMLInputElement>("模型");
    expect(model.value).toBe("missing-model");
    const row = await screen.findByRole("row", { name: /gpt-x/ });
    expect(row.textContent).toContain("1");
    expect(row.textContent).toContain("2");
  });

  it("a member who types the pricing URL is sent back to their own page", async () => {
    const requests = stubServer("member");
    window.location.hash = "#/pricing";
    render(<App />);
    signIn();
    expect(await screen.findByRole("heading", { name: /alice/ })).toBeTruthy();
    expect(screen.queryByRole("link", { name: "价目" })).toBeNull();
    expect(requests.some((r) => r.includes("/admin/pricing"))).toBe(false);
  });

  it("logging out revokes the server token before clearing the login", async () => {
    const requests = stubServer("admin");
    render(<App />);
    signIn();
    fireEvent.click(await screen.findByRole("button", { name: "退出" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "登录" })).toBeTruthy());
    expect(sessionStorage.getItem("mabiao.token")).toBeNull();
    expect(requests).toContain("POST /api/v1/logout");
  });
});

describe("成员管理", () => {
  it("shows last push and coverage per member, flagging someone who never pushed", async () => {
    stubServer("admin");
    window.location.hash = "#/members";
    render(<App />);
    signIn();
    expect(await screen.findByText(TODAY)).toBeTruthy();
    expect(screen.getAllByText("从未推送").length).toBe(1);
    expect(screen.getByText("2026-01-01（有缺口）")).toBeTruthy();
  });

  it("creates a member through the admin API and reloads the list", async () => {
    const requests = stubServer("admin");
    window.location.hash = "#/members";
    render(<App />);
    signIn();
    await screen.findByText(TODAY);
    fireEvent.change(screen.getByLabelText("新成员账号"), { target: { value: "bob" } });
    fireEvent.change(screen.getByLabelText("初始密码"), { target: { value: "a-long-password" } });
    fireEvent.click(screen.getByRole("button", { name: "创建成员" }));
    await waitFor(() => expect(requests).toContain("POST /api/v1/admin/accounts"));
    await waitFor(() =>
      expect(requests.filter((r) => r === "GET /api/v1/admin/accounts").length).toBeGreaterThan(1),
    );
  });

  it("deactivates a member only after the in-page confirmation", async () => {
    const requests = stubServer("admin");
    const native = vi.spyOn(window, "confirm");
    window.location.hash = "#/members";
    render(<App />);
    signIn();
    await screen.findByText(TODAY);

    const row = screen.getByRole("link", { name: "carol" }).closest("tr")!;
    fireEvent.click(within(row).getByRole("button", { name: "停用" }));
    const dialog = await screen.findByRole("alertdialog", { name: "停用 carol？" });
    expect(requests.some((r) => r.includes("/deactivate"))).toBe(false);

    fireEvent.click(within(dialog).getByRole("button", { name: "取消" }));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(requests.some((r) => r.includes("/deactivate"))).toBe(false);

    fireEvent.click(within(row).getByRole("button", { name: "停用" }));
    fireEvent.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "确认停用" }),
    );
    await waitFor(() => expect(requests).toContain("POST /api/v1/admin/accounts/3/deactivate"));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(native).not.toHaveBeenCalled();
  });
});

describe("团队价目删除", () => {
  it("deletes a price only after the in-page confirmation", async () => {
    const requests = stubServer("admin", true);
    const native = vi.spyOn(window, "confirm");
    window.location.hash = "#/pricing";
    render(<App />);
    signIn();
    fireEvent.click(await screen.findByRole("button", { name: "删除" }));
    const dialog = await screen.findByRole("alertdialog", { name: "删除这条团队价目？" });
    expect(dialog.textContent).toContain("gpt-x");
    expect(requests.some((r) => r.startsWith("DELETE"))).toBe(false);

    fireEvent.click(within(dialog).getByRole("button", { name: "确认删除" }));
    await waitFor(() => expect(requests).toContain("DELETE /api/v1/admin/pricing/prices/7"));
    expect((await screen.findByRole("status")).textContent).toContain("重算了 4 条");
    expect(native).not.toHaveBeenCalled();
  });
});
