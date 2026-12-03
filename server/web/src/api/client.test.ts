import { describe, expect, it, vi } from "vitest";
import { ApiError, createApi, toQueryString } from "./client";

function jsonResponse(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

function setup(respond: () => Response | Promise<Response>, token: string | null = "tok") {
  const fetchFn = vi.fn((_input: RequestInfo | URL, _init?: RequestInit) =>
    Promise.resolve(respond()),
  );
  const onUnauthorized = vi.fn();
  const api = createApi({ getToken: () => token, onUnauthorized, fetchFn });
  return { api, fetchFn, onUnauthorized };
}

describe("toQueryString", () => {
  it("skips undefined values and encodes the rest", () => {
    expect(toQueryString({ a: 1, b: undefined, c: "x y" })).toBe("?a=1&c=x+y");
    expect(toQueryString({})).toBe("");
  });
});

describe("createApi", () => {
  it("sends the bearer token on authenticated calls", async () => {
    const { api, fetchFn } = setup(() => jsonResponse(200, []));
    await api.accounts();
    const [, init] = fetchFn.mock.calls[0]!;
    expect((init?.headers as Record<string, string>).authorization).toBe("Bearer tok");
  });

  it("logs in without a token and with the protocol version", async () => {
    const { api, fetchFn } = setup(() =>
      jsonResponse(200, { token: "t", expires_at: "x", role: "admin", account: "root" }),
    );
    await api.login("root", "pw");
    const [, init] = fetchFn.mock.calls[0]!;
    expect((init?.headers as Record<string, string>).authorization).toBeUndefined();
    expect(JSON.parse(init?.body as string)).toEqual({
      protocol_version: 1,
      account: "root",
      password: "pw",
    });
  });

  it("builds the summary query from scope and timezone", async () => {
    const { api, fetchFn } = setup(() => jsonResponse(200, {}));
    await api.summary({ accountId: 3, from: "2026-03-01T00:00:00.000Z" }, 480);
    expect(fetchFn.mock.calls[0]![0]).toBe(
      "/api/v1/usage/summary?account_id=3&from=2026-03-01T00%3A00%3A00.000Z&tz_offset_minutes=480",
    );
  });

  it("turns the server error body into an ApiError with the Chinese message", async () => {
    const { api } = setup(() =>
      jsonResponse(403, { code: "forbidden", message: "只能查看自己的数据" }),
    );
    await expect(api.accounts()).rejects.toMatchObject({
      status: 403,
      code: "forbidden",
      message: "只能查看自己的数据",
    });
  });

  it("falls back to the status code when the error body is not JSON", async () => {
    const { api } = setup(() => new Response("<html>bad gateway</html>", { status: 502 }));
    const error = await api.accounts().catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).message).toContain("502");
  });

  it("signals logout on 401 for authenticated calls only", async () => {
    const expired = setup(() =>
      jsonResponse(401, { code: "token_expired", message: "登录已过期" }),
    );
    await expect(expired.api.me()).rejects.toBeInstanceOf(ApiError);
    expect(expired.onUnauthorized).toHaveBeenCalledOnce();

    const wrongPassword = setup(() =>
      jsonResponse(401, { code: "invalid_credentials", message: "账号或密码错误" }),
    );
    await expect(wrongPassword.api.login("a", "b")).rejects.toMatchObject({
      code: "invalid_credentials",
    });
    expect(wrongPassword.onUnauthorized).not.toHaveBeenCalled();
  });

  it("reports a network failure in plain words", async () => {
    const fetchFn = vi.fn(() => Promise.reject(new TypeError("Failed to fetch")));
    const api = createApi({ getToken: () => "t", onUnauthorized: vi.fn(), fetchFn });
    await expect(api.me()).rejects.toMatchObject({ status: 0, code: "network" });
  });

  it("reads a session detail and deletes it without choking on the empty 204 body", async () => {
    const detail = setup(() => jsonResponse(200, { session: { id: 7 } }));
    await detail.api.sessionDetail(7);
    expect(detail.fetchFn.mock.calls[0]![0]).toBe("/api/v1/sessions/7");

    const removal = setup(() => new Response(null, { status: 204 }));
    await expect(removal.api.deleteSession(7)).resolves.toBeUndefined();
    expect(removal.fetchFn.mock.calls[0]![1]?.method).toBe("DELETE");
  });

  it("filters the session list by project and by the work-notes mark", async () => {
    const { api, fetchFn } = setup(() => jsonResponse(200, { sessions: [], total: 0 }));
    await api.sessions({ projectId: 4 }, 50, 0, false);
    expect(fetchFn.mock.calls[0]![0]).toBe(
      "/api/v1/sessions?project_id=4&limit=50&offset=0&generated_by_work_notes=false",
    );
    await api.sessions({}, 50, 0, undefined, { q: "适配器", source: "codex", model: "slow" });
    expect(fetchFn.mock.calls[1]![0]).toBe(
      "/api/v1/sessions?source=codex&limit=50&offset=0&q=%E9%80%82%E9%85%8D%E5%99%A8&model=slow",
    );
    await api.summary({ from: "2026-03-01T00:00:00.000Z" }, 0, "week");
    expect(fetchFn.mock.calls[2]![0]).toBe(
      "/api/v1/usage/summary?from=2026-03-01T00%3A00%3A00.000Z&tz_offset_minutes=0&grain=week",
    );
  });

  it("calls the usage and pricing endpoints", async () => {
    const { api, fetchFn } = setup(() => jsonResponse(200, {}));
    await api.usage({ projectId: 4, from: "2026-03-01T00:00:00.000Z" }, 1000, 0, {
      costSource: "none",
    });
    await api.composition({ accountId: 2 });
    await api.behavior({ projectId: 4 });
    await api.devices(2);
    await api.workTimeline({ accountId: 2, source: "codex" }, 480);
    await api.pricing();
    await api.setPrice({
      model: "m",
      input: 0.001,
      output: 0.002,
      cache_read: 0,
      cache_creation: 0,
    });
    await api.deletePrice(8);
    await api.recomputePricing();
    const calls = fetchFn.mock.calls.map(([url, init]) => [url, init?.method]);
    expect(calls).toEqual([
      [
        "/api/v1/usage?project_id=4&from=2026-03-01T00%3A00%3A00.000Z&limit=1000&offset=0&unified_cost_source=none",
        "GET",
      ],
      ["/api/v1/usage/composition?account_id=2", "GET"],
      ["/api/v1/sessions/behavior?project_id=4", "GET"],
      ["/api/v1/accounts/2/devices", "GET"],
      ["/api/v1/work-timeline?account_id=2&source=codex&tz_offset_minutes=480", "GET"],
      ["/api/v1/admin/pricing", "GET"],
      ["/api/v1/admin/pricing/prices", "PUT"],
      ["/api/v1/admin/pricing/prices/8", "DELETE"],
      ["/api/v1/admin/pricing/recompute", "POST"],
    ]);
  });

  it("calls the project endpoints", async () => {
    const { api, fetchFn } = setup(() => jsonResponse(200, {}));
    await api.project(4, { accountId: 2 }, 480);
    await api.adminProjects();
    await api.renameProject(4, "新名字");
    await api.mergeProject(4, 9);
    const calls = fetchFn.mock.calls.map(([url, init]) => [url, init?.method, init?.body]);
    expect(calls).toEqual([
      ["/api/v1/projects/4?account_id=2&tz_offset_minutes=480", "GET", undefined],
      ["/api/v1/admin/projects", "GET", undefined],
      ["/api/v1/admin/projects/4", "PUT", JSON.stringify({ name: "新名字" })],
      ["/api/v1/admin/projects/4/merge", "POST", JSON.stringify({ into_project_id: 9 })],
    ]);
  });
});
