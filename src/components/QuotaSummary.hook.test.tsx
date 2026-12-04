import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import type { OfficialQuotaDto, OfficialQuotaRow, OfficialQuotaWindow } from "../types";
import { OfficialQuotaPanel } from "./OfficialQuotaPanel";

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

function listOrder(): string[] {
  return [
    ...document.querySelectorAll(
      ".official-quota-list > [data-quota-summary], .official-quota-list > [data-quota-provider]",
    ),
  ].map(
    (node) =>
      node.getAttribute("data-quota-summary") ?? node.getAttribute("data-quota-provider") ?? "",
  );
}

describe("home official quota multi-account summary", () => {
  afterEach(() => {
    cleanup();
    localStorage.clear();
  });

  it("shows one summary above a builtin group with two effective snapshots and skips single, custom, and thin groups", () => {
    render(
      <OfficialQuotaPanel
        data={makeQuota([
          makeRow({
            provider: "codex",
            application: "本机 Codex",
            freshness: "official",
            windows: [makeWindow("session_5h", "5 小时", 80), makeWindow("weekly", "7 天", 10)],
          }),
          makeRow({
            provider: "acct:codex:aaaaaaaaaaaaaaaa",
            application: "Codex · 工作号",
            freshness: "official",
            windows: [makeWindow("session_5h", "5 小时", 40), makeWindow("weekly", "7 天", 96)],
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
          makeRow({
            provider: "antigravity",
            application: "Antigravity",
            freshness: "official",
            windows: [makeWindow("session_5h", "5 小时", 15)],
          }),
          makeRow({
            provider: "acct:antigravity:bbbbbbbbbbbbbbbb",
            application: "Antigravity · 失效",
            freshness: "unavailable",
          }),
        ])}
        onQuota={() => undefined}
        onError={() => undefined}
      />,
    );

    expect(screen.getAllByText("已汇总 2 / 2 账号")).toHaveLength(1);
    expect(screen.getByText("中转甲")).toBeTruthy();
    expect(screen.getByText("中转乙")).toBeTruthy();
    expect(screen.getByText("Claude Code")).toBeTruthy();
    expect(listOrder()).toEqual([
      "codex",
      "codex",
      "acct:codex:aaaaaaaaaaaaaaaa",
      "claude",
      "custom:aaaaaa",
      "custom:bbbbbb",
      "antigravity",
      "acct:antigravity:bbbbbbbbbbbbbbbb",
    ]);
  });

  it("aligns equal-weight segments by window kind and follows display mode for number, fill, and tone", () => {
    const rows = [
      makeRow({
        provider: "codex",
        application: "本机 Codex",
        freshness: "official",
        windows: [
          makeWindow("session_5h", "5 小时", 80),
          makeWindow("weekly", "7 天", 10),
          makeWindow("daily", "按日", 90),
        ],
      }),
      makeRow({
        provider: "acct:codex:aaaaaaaaaaaaaaaa",
        application: "Codex · 工作号",
        freshness: "official",
        windows: [
          makeWindow("session_5h", "5 小时", 40),
          makeWindow("weekly", "7 天", 96),
          makeWindow("on_demand", "按需", 70),
        ],
      }),
    ];

    const { unmount } = render(
      <OfficialQuotaPanel
        data={makeQuota(rows, "used")}
        onQuota={() => undefined}
        onError={() => undefined}
      />,
    );
    expect(kindOrder()).toEqual(["session_5h", "weekly", "daily", "on_demand"]);
    expectSegment("session_5h", 0, "本机 Codex", "80%", "80%", "warn");
    expectSegment("session_5h", 1, "Codex · 工作号", "40%", "40%", "ok");
    expectSegment("weekly", 0, "本机 Codex", "10%", "10%", "ok");
    expectSegment("weekly", 1, "Codex · 工作号", "96%", "96%", "danger");
    expectSegment("daily", 0, "本机 Codex", "90%", "90%", "danger");
    expectSegment("on_demand", 0, "Codex · 工作号", "70%", "70%", "warn");
    expect(kindSegments("daily")).toHaveLength(1);
    expect(kindSegments("session_5h")).toHaveLength(2);
    unmount();

    render(
      <OfficialQuotaPanel
        data={makeQuota(rows, "remaining")}
        onQuota={() => undefined}
        onError={() => undefined}
      />,
    );
    expectSegment("session_5h", 0, "本机 Codex", "剩 20%", "20%", "warn");
    expectSegment("session_5h", 1, "Codex · 工作号", "剩 60%", "60%", "ok");
    expectSegment("weekly", 0, "本机 Codex", "剩 90%", "90%", "ok");
    expectSegment("weekly", 1, "Codex · 工作号", "剩 4%", "4%", "danger");
    expectSegment("daily", 0, "本机 Codex", "剩 10%", "10%", "danger");
    expectSegment("on_demand", 0, "Codex · 工作号", "剩 30%", "30%", "warn");
  });

  it("counts official and stale snapshots, drops unavailable and todo, and marks stale segments", () => {
    render(
      <OfficialQuotaPanel
        data={makeQuota([
          makeRow({
            provider: "codex",
            application: "本机 Codex",
            freshness: "official",
            windows: [makeWindow("session_5h", "5 小时", 80)],
          }),
          makeRow({
            provider: "acct:codex:bbbbbbbbbbbbbbbb",
            application: "Codex · 备用号",
            freshness: "stale",
            windows: [makeWindow("session_5h", "5 小时", 55)],
          }),
          makeRow({
            provider: "acct:codex:cccccccccccccccc",
            application: "Codex · 失效",
            freshness: "unavailable",
            windows: [makeWindow("session_5h", "5 小时", 99)],
          }),
          makeRow({
            provider: "acct:codex:dddddddddddddddd",
            application: "Codex · 待办",
            freshness: "official",
            todo: "登录已失效，请在设置页重新授权或重新导入",
            windows: [makeWindow("session_5h", "5 小时", 12)],
          }),
        ])}
        onQuota={() => undefined}
        onError={() => undefined}
      />,
    );

    expect(screen.getByText("已汇总 2 / 4 账号")).toBeTruthy();
    const segments = kindSegments("session_5h");
    expect(segments).toHaveLength(2);
    expect(segments[0]?.classList.contains("is-stale")).toBe(false);
    expect(segments[0]?.getAttribute("title")).toContain("本机 Codex");
    expect(segments[1]?.classList.contains("is-stale")).toBe(true);
    expect(segments[1]?.getAttribute("title")).toContain("Codex · 备用号");
    expect(segments[1]?.getAttribute("title")).toContain("已过期");
    const titles = segments.map((segment) => segment.getAttribute("title") ?? "").join("\n");
    expect(titles).not.toContain("Codex · 失效");
    expect(titles).not.toContain("Codex · 待办");
  });

  it("groups a saved account by base_provider when that overrides the id slug", () => {
    render(
      <OfficialQuotaPanel
        data={makeQuota([
          makeRow({
            provider: "claude",
            application: "Claude Code",
            freshness: "official",
            windows: [makeWindow("weekly", "7 天", 30)],
          }),
          makeRow({
            provider: "acct:codex:eeeeeeeeeeeeeeee",
            base_provider: "claude",
            application: "Codex · 归到 Claude",
            freshness: "stale",
            windows: [makeWindow("weekly", "7 天", 44)],
          }),
          makeRow({
            provider: "codex",
            application: "本机 Codex",
            freshness: "official",
            windows: [makeWindow("weekly", "7 天", 12)],
          }),
        ])}
        onQuota={() => undefined}
        onError={() => undefined}
      />,
    );

    expect(screen.getAllByText("已汇总 2 / 2 账号")).toHaveLength(1);
    expect(document.querySelector("[data-quota-summary='claude']")).toBeTruthy();
    expect(document.querySelector("[data-quota-summary='codex']")).toBeNull();
    const titles = [
      ...document.querySelectorAll("[data-quota-summary='claude'] .quota-summary-segment"),
    ].map((segment) => segment.getAttribute("title") ?? "");
    expect(titles.some((title) => title.includes("Claude Code"))).toBe(true);
    expect(titles.some((title) => title.includes("Codex · 归到 Claude"))).toBe(true);
    expect(titles.some((title) => title.includes("本机 Codex"))).toBe(false);
  });

  it("starts expanded and persists collapse across a remount", () => {
    localStorage.clear();
    const data = makeQuota([
      makeRow({
        provider: "codex",
        application: "本机 Codex",
        freshness: "official",
        windows: [makeWindow("session_5h", "5 小时", 80)],
      }),
      makeRow({
        provider: "acct:codex:aaaaaaaaaaaaaaaa",
        application: "Codex · 工作号",
        freshness: "official",
        windows: [makeWindow("session_5h", "5 小时", 40)],
      }),
    ]);
    const { unmount } = render(
      <OfficialQuotaPanel data={data} onQuota={() => undefined} onError={() => undefined} />,
    );
    expect(summaryRoot().querySelector("[data-window-kind='session_5h']")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "收起多账号汇总" }));
    expect(summaryRoot().querySelector("[data-window-kind='session_5h']")).toBeNull();
    expect(screen.getByText("已汇总 2 / 2 账号")).toBeTruthy();
    expect(localStorage.getItem("mabiao:overview-section:quota-summary:home:codex")).toBe("0");

    unmount();
    render(<OfficialQuotaPanel data={data} onQuota={() => undefined} onError={() => undefined} />);
    expect(summaryRoot().querySelector("[data-window-kind='session_5h']")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "展开多账号汇总" }));
    expect(summaryRoot().querySelector("[data-window-kind='session_5h']")).toBeTruthy();
    expect(localStorage.getItem("mabiao:overview-section:quota-summary:home:codex")).toBe("1");
  });
});

function summaryRoot(): Element {
  const node = document.querySelector("[data-quota-summary='codex']");
  if (!node) throw new Error("missing codex summary");
  return node;
}

function kindOrder(): string[] {
  return [...summaryRoot().querySelectorAll("[data-window-kind]")].map(
    (node) => node.getAttribute("data-window-kind") ?? "",
  );
}

function kindSegments(kind: string): Element[] {
  const row = summaryRoot().querySelector(`[data-window-kind='${kind}']`);
  expect(row).not.toBeNull();
  return [...(row?.querySelectorAll(".quota-summary-segment") ?? [])];
}

function expectSegment(
  kind: string,
  index: number,
  account: string,
  text: string,
  width: string,
  tone: "ok" | "warn" | "danger",
) {
  const segment = kindSegments(kind)[index];
  expect(segment, kind).toBeTruthy();
  expect(segment?.getAttribute("title")).toContain(account);
  expect(segment?.querySelector(".quota-summary-pct")?.textContent).toBe(text);
  expect(segment?.querySelector(".quota-summary-pct")?.classList.contains(`tone-${tone}`)).toBe(
    true,
  );
  const fill = segment?.querySelector("i");
  expect(fill?.style.width).toBe(width);
  expect(fill?.classList.contains(`tone-${tone}`)).toBe(true);
  expect((segment as HTMLElement).style.flex).toBe("1 1 0px");
}
