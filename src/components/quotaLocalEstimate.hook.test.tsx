import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import TrayQuotaApp from "../TrayQuotaApp";
import { setActiveLocale } from "../i18n/index";
import type { QuotaCardItem } from "../lib/quotaAccountCards";
import type {
  OfficialQuotaDto,
  OfficialQuotaRow,
  OfficialQuotaWindow,
  QuotaLocalEstimateDto,
} from "../types";
import { OfficialQuotaPanel } from "./OfficialQuotaPanel";
import { QuotaAccountCard } from "./QuotaAccountCard";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(() => Promise.resolve(() => undefined)),
}));

vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({
    setSize: vi.fn(() => Promise.resolve()),
    hide: vi.fn(() => Promise.resolve()),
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

const CURRENT_ESTIMATE: QuotaLocalEstimateDto = {
  period: "current",
  estimated_window_tokens: 1_200_000,
  estimated_api_usd: 12.5,
  partial_pricing: false,
  window_start: "2026-09-10T07:00:00Z",
  window_end: "2026-09-10T12:00:00Z",
  local_tokens: 300_000,
  local_api_usd: 3.125,
  used_percent: 25,
};

const PREVIOUS_ESTIMATE: QuotaLocalEstimateDto = {
  period: "previous",
  estimated_window_tokens: 1_000_000,
  estimated_api_usd: 5.4,
  partial_pricing: false,
  window_start: "2026-09-10T07:00:00Z",
  window_end: "2026-09-10T12:00:00Z",
  local_tokens: 250_000,
  local_api_usd: 1.35,
  used_percent: 25,
};

function makeWindow(overrides: Partial<OfficialQuotaWindow> = {}): OfficialQuotaWindow {
  return {
    kind: "session_5h",
    label: "5 小时",
    used_percent: 25,
    resets_at: "2026-09-10T12:00:00Z",
    window_seconds: 18_000,
    used_amount: null,
    limit_amount: null,
    currency: null,
    exhaust: null,
    local_estimate: null,
    ...overrides,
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

function makeCardProps(windows: OfficialQuotaWindow[]) {
  const card: QuotaCardItem = {
    key: "claude",
    provider: "claude",
    providerLabel: "Claude",
    title: "Claude",
    subtitle: null,
    sourceLabel: "本机",
    isCurrent: true,
    enabled: true,
    plan: "Pro",
    profileDir: null,
    account: null,
    refreshTarget: "claude",
    row: {
      provider: "claude",
      application: "Claude",
      windows,
      freshness: "official",
      captured_at: "2026-09-10T10:00:00Z",
      error: null,
      todo: null,
      plan: "Pro",
    },
  };
  const noop = vi.fn();
  return {
    card,
    staleAfterMinutes: 10,
    nowMs: Date.parse("2026-09-10T10:05:00Z"),
    busy: false,
    refreshing: false,
    editing: false,
    pendingDelete: false,
    draft: null,
    onDraftChange: noop,
    onStartEdit: noop,
    onCancelEdit: noop,
    onSaveEdit: noop,
    onBrowseDraftDir: noop,
    onToggleEnabled: noop,
    onRefreshCard: noop,
    onRequestDelete: noop,
    onCancelDelete: noop,
    onConfirmDelete: noop,
    onSaveBuiltinLocal: noop,
    onReauthorize: noop,
  };
}

describe("official quota local whole-window estimate UI", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    window.localStorage.clear();
    setActiveLocale("zh-CN");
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
    setActiveLocale("zh-CN");
  });

  it("renders current whole-window throughput, API value, and visible local-only caveat on OfficialQuotaPanel", () => {
    const data = makeQuota([
      {
        provider: "claude",
        application: "Claude",
        windows: [makeWindow({ local_estimate: CURRENT_ESTIMATE })],
        freshness: "official",
        captured_at: "2026-09-10T10:00:00Z",
        error: null,
        todo: null,
        plan: "Pro",
      },
      {
        provider: "cursor",
        application: "Cursor",
        windows: [makeWindow({ kind: "billing_cycle", label: "月度周期", local_estimate: null })],
        freshness: "official",
        captured_at: "2026-09-10T10:00:00Z",
        error: null,
        todo: null,
        plan: "Pro",
      },
    ]);

    render(<OfficialQuotaPanel data={data} onQuota={vi.fn()} onError={vi.fn()} />);

    const line = screen.getByText("整窗 ≈ 1.2M tokens · ≈ $12.50 API 标价");
    expect(line.getAttribute("data-quota-local-estimate")).toBe("current");
    expect(screen.getAllByText("仅基于本机调用估算，多设备共用偏低")).toHaveLength(1);
    expect(document.querySelectorAll("[data-quota-local-estimate]")).toHaveLength(1);
  });

  it("renders persisted previous-cycle estimate with explicit source period on newly reset windows", () => {
    const data = makeQuota([
      {
        provider: "claude",
        application: "Claude",
        windows: [
          makeWindow({
            used_percent: 2,
            resets_at: "2026-09-10T17:00:00Z",
            local_estimate: PREVIOUS_ESTIMATE,
          }),
        ],
        freshness: "official",
        captured_at: "2026-09-10T12:15:00Z",
        error: null,
        todo: null,
        plan: "Pro",
      },
    ]);

    render(<OfficialQuotaPanel data={data} onQuota={vi.fn()} onError={vi.fn()} />);

    const el = document.querySelector("[data-quota-local-estimate='previous']");
    expect(el).not.toBeNull();
    expect(el?.textContent).toContain("上期（");
    expect(el?.textContent).toContain("整窗 ≈ 1M tokens · ≈ $5.40 API 标价");
    expect(screen.getByText("仅基于本机调用估算，多设备共用偏低")).toBeTruthy();
  });

  it("renders token-only estimate without API price when models are unpriced and renders on QuotaAccountCard", () => {
    const unpricedEstimate: QuotaLocalEstimateDto = {
      ...CURRENT_ESTIMATE,
      estimated_api_usd: null,
      local_api_usd: null,
      partial_pricing: true,
    };

    render(<QuotaAccountCard {...makeCardProps([makeWindow({ local_estimate: unpricedEstimate })])} />);

    const el = document.querySelector("[data-quota-local-estimate='current']");
    expect(el?.textContent).toBe("整窗 ≈ 1.2M tokens");
    expect(el?.textContent).not.toContain("API 标价");
    expect(screen.getByText("仅基于本机调用估算，多设备共用偏低")).toBeTruthy();
  });

  it("omits estimate line and caveat completely on TrayQuotaApp popup", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_official_quota") {
        return Promise.resolve(
          makeQuota([
            {
              provider: "claude",
              application: "Claude",
              windows: [makeWindow({ local_estimate: CURRENT_ESTIMATE })],
              freshness: "official",
              captured_at: "2026-09-10T10:00:00Z",
              error: null,
              todo: null,
              plan: "Pro",
            },
          ]),
        );
      }
      return Promise.resolve(null);
    });

    render(<TrayQuotaApp />);

    expect(await screen.findByText("5 小时")).toBeTruthy();
    expect(document.querySelector("[data-quota-local-estimate]")).toBeNull();
    expect(screen.queryByText("仅基于本机调用估算，多设备共用偏低")).toBeNull();
    expect(screen.queryByText(/API 标价/)).toBeNull();
  });

  it("renders English locale strings and partial-pricing tooltip for current and previous estimates", () => {
    setActiveLocale("en");
    const partialCurrent: QuotaLocalEstimateDto = {
      ...CURRENT_ESTIMATE,
      partial_pricing: true,
    };
    const crossDayPrevious: QuotaLocalEstimateDto = {
      ...PREVIOUS_ESTIMATE,
      window_start: "2026-09-03T07:00:00Z",
      window_end: "2026-09-10T07:00:00Z",
      partial_pricing: true,
    };

    render(
      <QuotaAccountCard
        {...makeCardProps([
          makeWindow({ kind: "session_5h", local_estimate: partialCurrent }),
          makeWindow({
            kind: "weekly",
            label: "7 天",
            used_percent: 2,
            resets_at: "2026-09-17T07:00:00Z",
            window_seconds: 604_800,
            local_estimate: crossDayPrevious,
          }),
        ])}
      />,
    );

    const currentEl = document.querySelector("[data-quota-local-estimate='current']");
    expect(currentEl?.textContent).toBe("Window ≈ 1.2M tokens · ≈ $12.50 API list price");
    expect(currentEl?.getAttribute("title")).toContain("Includes unpriced models");

    const prevEl = document.querySelector("[data-quota-local-estimate='previous']");
    expect(prevEl?.textContent).toContain("Prev (");
    expect(prevEl?.textContent).toContain("window ≈ 1M tokens · ≈ $5.40 API list price");
    expect(prevEl?.getAttribute("title")).toContain("Source cycle");
    expect(prevEl?.getAttribute("title")).toContain("Includes unpriced models");

    expect(
      screen.getByText("Estimated from local usage only; lower when shared across devices"),
    ).toBeTruthy();
  });
});
