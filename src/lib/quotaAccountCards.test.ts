import { describe, expect, it } from "vitest";
import type { OfficialQuotaRow, OfficialQuotaWindow } from "../types";
import {
  buildQuotaAccountCards,
  buildQuotaPlatformFacets,
  filterQuotaAccountCards,
  quotaBarTone,
} from "./quotaAccountCards";
import type { QuotaAccountDto } from "./quotaAccountMeta";

function win(label: string, usedPercent: number): OfficialQuotaWindow {
  return {
    kind: label,
    label,
    used_percent: usedPercent,
    resets_at: null,
    used_amount: null,
    limit_amount: null,
    currency: null,
    exhaust: null,
  };
}

describe("quotaAccountCards", () => {
  it("merges managed accounts with live rows, preserves disabled accounts, includes builtin local rows, and excludes custom rows", () => {
    const rows: OfficialQuotaRow[] = [
      {
        provider: "acct:codex:2222222222222222",
        base_provider: "codex",
        account_label: "工作号",
        application: "Codex",
        windows: [win("5 小时", 25)],
        freshness: "official",
        captured_at: "2026-11-29T12:00:00Z",
        error: null,
        todo: null,
        plan: "Plus",
        is_active_local: true,
      },
      {
        provider: "claude",
        application: "Claude Code",
        windows: [win("5 小时", 60)],
        freshness: "official",
        captured_at: "2026-11-29T12:00:00Z",
        error: null,
        todo: null,
        plan: "Pro",
      },
      {
        provider: "custom:abc123",
        application: "中转站",
        windows: [],
        freshness: "official",
        captured_at: null,
        error: null,
        todo: null,
        plan: null,
      },
    ];
    const accounts: QuotaAccountDto[] = [
      {
        id: "acct:codex:1111111111111111",
        provider: "codex",
        name: "备用号",
        hint: "backup@example.com",
        source: "oauth",
        enabled: false,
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

    const cards = buildQuotaAccountCards(rows, accounts);
    expect(cards.map((card) => card.key)).toEqual([
      "acct:codex:2222222222222222",
      "acct:codex:1111111111111111",
      "claude",
    ]);
    expect(cards[0]?.isCurrent).toBe(true);
    expect(cards[0]?.plan).toBe("Plus");
    expect(cards[1]?.enabled).toBe(false);
    expect(cards[1]?.row).toBeNull();
    expect(cards[2]?.account).toBeNull();
    expect(cards[2]?.isCurrent).toBe(true);

    const facets = buildQuotaPlatformFacets(cards);
    expect(facets).toEqual([
      { provider: "codex", label: "Codex", count: 2 },
      { provider: "claude", label: "Claude Code", count: 1 },
    ]);

    expect(filterQuotaAccountCards(cards, "codex", "").map((card) => card.key)).toEqual([
      "acct:codex:2222222222222222",
      "acct:codex:1111111111111111",
    ]);
    expect(filterQuotaAccountCards(cards, "all", "backup@example").map((card) => card.key)).toEqual([
      "acct:codex:1111111111111111",
    ]);
  });

  it("classifies quota bar tones by used percentage", () => {
    expect(quotaBarTone(0)).toBe("ok");
    expect(quotaBarTone(69)).toBe("ok");
    expect(quotaBarTone(70)).toBe("warn");
    expect(quotaBarTone(89)).toBe("warn");
    expect(quotaBarTone(90)).toBe("danger");
    expect(quotaBarTone(100)).toBe("danger");
  });
});
