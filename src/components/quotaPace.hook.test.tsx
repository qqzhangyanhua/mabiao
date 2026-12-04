import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { BillingWindows } from "./BillingWindows";
import { OfficialQuotaWindows } from "./OfficialQuotaWindows";
import { QuotaAccountCard } from "./QuotaAccountCard";
import { QuotaDisplayModeProvider } from "./QuotaDisplayMode";
import type { BillingWindowsDto, OfficialQuotaWindow } from "../types";
import type { QuotaCardItem } from "../lib/quotaAccountCards";

const NOW = Date.parse("2026-08-18T12:00:00Z");

const paceWindow: OfficialQuotaWindow = {
  kind: "session_5h",
  label: "5 小时",
  used_percent: 40,
  resets_at: "2026-08-18T16:00:00Z",
  window_seconds: 18_000,
  used_amount: null,
  limit_amount: null,
  currency: null,
  exhaust: null,
};

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("official quota pace mark", () => {
  it("draws the even-pace tick on an official window and flips remaining", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-08-18T12:00:00Z"));
    const { rerender } = render(
      <QuotaDisplayModeProvider mode="used">
        <OfficialQuotaWindows windows={[paceWindow]} />
      </QuotaDisplayModeProvider>,
    );
    expect(screen.getByText("40%")).toBeTruthy();
    const tick = document.querySelector(".quota-pace-tick") as HTMLElement;
    expect(tick.style.left).toBe("20%");
    expect(document.querySelector(".billing-bar")?.getAttribute("title")).toContain("应已用 20%");
    expect(document.querySelector(".billing-bar")?.getAttribute("title")).toContain("快于匀速");

    rerender(
      <QuotaDisplayModeProvider mode="remaining">
        <OfficialQuotaWindows windows={[paceWindow]} />
      </QuotaDisplayModeProvider>,
    );
    expect(screen.getByText("剩 60%")).toBeTruthy();
    expect((document.querySelector(".quota-pace-tick") as HTMLElement).style.left).toBe("80%");
    expect(document.querySelector(".billing-bar i")?.getAttribute("style")).toContain("width: 60%");
    expect(document.querySelector(".billing-bar")?.getAttribute("title")).toContain("应剩余 80%");
  });

  it("does not draw a tick without window length", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-08-18T12:00:00Z"));
    render(
      <OfficialQuotaWindows windows={[{ ...paceWindow, window_seconds: null }]} />,
    );
    expect(screen.getByText("40%")).toBeTruthy();
    expect(document.querySelector(".quota-pace-tick")).toBeNull();
  });

  it("keeps card tone on used percent while the fill shows remaining", () => {
    render(
      <QuotaDisplayModeProvider mode="remaining">
        <QuotaAccountCard {...cardProps(70)} />
      </QuotaDisplayModeProvider>,
    );
    const label = screen.getByText("剩 30%");
    expect(label.className).toContain("tone-warn");
    expect(document.querySelector(".quota-card-bar i")?.getAttribute("style")).toContain("width: 30%");
    expect(document.querySelector(".quota-card-bar i")?.className).toContain("tone-warn");
  });

  it("stays ok below 70 used and danger at 90 used in remaining mode", () => {
    const { rerender } = render(
      <QuotaDisplayModeProvider mode="remaining">
        <QuotaAccountCard {...cardProps(69)} />
      </QuotaDisplayModeProvider>,
    );
    expect(screen.getByText("剩 31%").className).toContain("tone-ok");
    rerender(
      <QuotaDisplayModeProvider mode="remaining">
        <QuotaAccountCard {...cardProps(90)} />
      </QuotaDisplayModeProvider>,
    );
    expect(screen.getByText("剩 10%").className).toContain("tone-danger");
    expect(document.querySelector(".quota-card-bar i")?.getAttribute("style")).toContain("width: 10%");
  });

  it("does not draw the pace tick on the local 5h estimate", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-08-18T12:00:00Z"));
    render(<BillingWindows data={billing()} />);
    expect(document.querySelector(".billing-bar")).toBeTruthy();
    expect(document.querySelector(".quota-pace-tick")).toBeNull();
    expect(document.querySelector(".billing-bar")?.className).not.toContain("has-pace");
  });
});

function cardProps(used: number) {
  const card: QuotaCardItem = {
    key: "claude",
    provider: "claude",
    providerLabel: "Claude",
    title: "Claude",
    subtitle: null,
    sourceLabel: "本机",
    isCurrent: true,
    enabled: true,
    plan: null,
    profileDir: null,
    account: null,
    refreshTarget: null,
    row: {
      provider: "claude",
      application: "Claude",
      windows: [{ ...paceWindow, used_percent: used }],
      freshness: "official",
      captured_at: "2026-08-18T12:00:00Z",
      error: null,
      todo: null,
      plan: null,
    },
  };
  const noop = vi.fn();
  return {
    card,
    staleAfterMinutes: 10,
    nowMs: NOW,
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

function billing(): BillingWindowsDto {
  return {
    now: "2026-08-18T12:00:00Z",
    window_hours: 5,
    recent: [],
    weekly_window_days: 7,
    weekly: [],
    current: [
      {
        source: "claude",
        application: "Claude",
        start: "2026-08-18T10:00:00Z",
        end: "2026-08-18T15:00:00Z",
        last_activity: "2026-08-18T12:00:00Z",
        is_active: true,
        elapsed_minutes: 120,
        remaining_minutes: 180,
        total_tokens: 100,
        input_tokens: 40,
        output_tokens: 60,
        cache_read_tokens: 0,
        cache_creation_tokens: 0,
        reasoning_tokens: 0,
        session_count: 1,
        cost: 1,
        unpriced: false,
        burn: null,
        projection: null,
      },
    ],
  };
}
