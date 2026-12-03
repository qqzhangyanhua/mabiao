import { describe, expect, it } from "vitest";
import { applyProviderRefresh } from "./officialQuotaRefresh";
import type { OfficialQuotaDto, OfficialQuotaRow } from "../types";

function row(provider: string, percent: number): OfficialQuotaRow {
  return {
    provider,
    application: provider,
    windows: [
      {
        kind: "session",
        label: "5 小时",
        used_percent: percent,
        resets_at: null,
        used_amount: null,
        limit_amount: null,
        currency: null,
        exhaust: null,
      },
    ],
    freshness: "official",
    captured_at: null,
    error: null,
    todo: null,
    plan: null,
  };
}

function dto(rows: OfficialQuotaRow[]): OfficialQuotaDto {
  return {
    rows,
    alerts_enabled: true,
    stale_after_minutes: 10,
    undetected: [],
    hidden_providers: [],
  };
}

describe("applyProviderRefresh", () => {
  it("keeps the sibling row from the current snapshot when the incoming snapshot is stale", () => {
    const current = dto([row("codex", 15), row("claude", 40)]);
    const incoming = dto([row("codex", 15), row("claude", 20)]);

    const merged = applyProviderRefresh(current, incoming, "codex");

    expect(merged.rows[0]?.windows[0]?.used_percent).toBe(15);
    expect(merged.rows[1]?.windows[0]?.used_percent).toBe(40);
  });

  it("applies two single-row refreshes without letting the later stale snapshot erase the earlier row", () => {
    const initial = dto([row("codex", 90), row("claude", 20)]);
    const codexResponse = dto([row("codex", 15), row("claude", 20)]);
    const claudeResponse = dto([row("codex", 90), row("claude", 40)]);

    const afterCodex = applyProviderRefresh(initial, codexResponse, "codex");
    const afterBoth = applyProviderRefresh(afterCodex, claudeResponse, "claude");

    expect(afterBoth.rows[0]?.windows[0]?.used_percent).toBe(15);
    expect(afterBoth.rows[1]?.windows[0]?.used_percent).toBe(40);
    expect(afterBoth.alerts_enabled).toBe(true);
  });

  it("uses the incoming snapshot when there is no current one, and leaves current alone when the row is missing", () => {
    const incoming = dto([row("codex", 15)]);
    expect(applyProviderRefresh(null, incoming, "codex")).toBe(incoming);
    expect(applyProviderRefresh(incoming, dto([]), "codex")).toBe(incoming);
  });
});
