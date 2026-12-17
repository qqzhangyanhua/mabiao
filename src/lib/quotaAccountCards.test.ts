import { describe, expect, it } from "vitest";
import type { OfficialQuotaRow, OfficialQuotaWindow } from "../types";
import {
  buildQuotaAccountCards,
  buildQuotaPlatformFacets,
  cardRemainingPercent,
  computeOverviewSwitchRecommendations,
  computeSwitchRecommendations,
  filterQuotaAccountCards,
  quotaBarTone,
  sortQuotaAccountCards,
} from "./quotaAccountCards";
import { formatAvailableCredits, formatLastSwitchedAt } from "./officialQuotaDisplay";
import { isolatedLaunchCommand, type QuotaAccountDto } from "./quotaAccountMeta";

function win(label: string, usedPercent: number, resetsAt: string | null = null): OfficialQuotaWindow {
  return {
    kind: label,
    label,
    used_percent: usedPercent,
    resets_at: resetsAt,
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

  it("hides uuid account names and falls back to the provider label", () => {
    const uuid = "12b6259d-a38a-4462-8587-be5dcf34d230";
    const cards = buildQuotaAccountCards(
      [
        {
          provider: "acct:grok:1",
          base_provider: "grok",
          account_label: uuid,
          application: "Grok",
          windows: [],
          freshness: "official",
          captured_at: null,
          error: null,
          todo: null,
          plan: null,
          is_active_local: true,
        },
      ],
      [
        {
          id: "acct:grok:1",
          provider: "grok",
          name: uuid,
          hint: uuid,
          source: "local_snapshot",
          enabled: true,
        },
      ],
    );
    expect(cards[0]?.title).toBe("Grok CLI");
    expect(cards[0]?.subtitle).toBeNull();
  });

  it("classifies quota bar tones by used percentage", () => {
    expect(quotaBarTone(0)).toBe("ok");
    expect(quotaBarTone(69)).toBe("ok");
    expect(quotaBarTone(70)).toBe("warn");
    expect(quotaBarTone(89)).toBe("warn");
    expect(quotaBarTone(90)).toBe("danger");
    expect(quotaBarTone(100)).toBe("danger");
  });

  it("sorts cards by remaining headroom, tightest usage, and earliest reset", () => {
    const accounts: QuotaAccountDto[] = [
      { id: "acct:codex:a", provider: "codex", name: "号 A", hint: "a@x", source: "oauth", enabled: true },
      { id: "acct:codex:b", provider: "codex", name: "号 B", hint: "b@x", source: "oauth", enabled: true },
      { id: "acct:codex:c", provider: "codex", name: "号 C", hint: "c@x", source: "oauth", enabled: true },
    ];
    const rows: OfficialQuotaRow[] = [
      {
        provider: "acct:codex:a",
        base_provider: "codex",
        application: "Codex",
        windows: [win("5 小时", 92, "2026-11-30T08:00:00Z")],
        freshness: "official",
        captured_at: "2026-11-30T05:00:00Z",
        error: null,
        todo: null,
        plan: "Plus",
        is_active_local: true,
      },
      {
        provider: "acct:codex:b",
        base_provider: "codex",
        application: "Codex",
        windows: [win("5 小时", 14, "2026-11-30T10:00:00Z")],
        freshness: "official",
        captured_at: "2026-11-30T05:00:00Z",
        error: null,
        todo: null,
        plan: "Plus",
      },
      {
        provider: "acct:codex:c",
        base_provider: "codex",
        application: "Codex",
        windows: [win("5 小时", 50, "2026-11-30T06:00:00Z")],
        freshness: "official",
        captured_at: "2026-11-30T05:00:00Z",
        error: null,
        todo: null,
        plan: "Plus",
      },
    ];
    const cards = buildQuotaAccountCards(rows, accounts);
    expect(cardRemainingPercent(cards[0])).toBe(8);
    expect(sortQuotaAccountCards(cards, "headroom_desc").map((c) => c.key)).toEqual([
      "acct:codex:b",
      "acct:codex:c",
      "acct:codex:a",
    ]);
    expect(sortQuotaAccountCards(cards, "used_desc").map((c) => c.key)).toEqual([
      "acct:codex:a",
      "acct:codex:c",
      "acct:codex:b",
    ]);
    expect(sortQuotaAccountCards(cards, "reset_asc").map((c) => c.key)).toEqual([
      "acct:codex:c",
      "acct:codex:a",
      "acct:codex:b",
    ]);
  });

  it("recommends the roomiest switchable backup when current account is tight or errored", () => {
    const accounts: QuotaAccountDto[] = [
      { id: "acct:codex:cur", provider: "codex", name: "主力", hint: "main@x", source: "oauth", enabled: true },
      { id: "acct:codex:bak", provider: "codex", name: "备用", hint: "bak@x", source: "oauth", enabled: true },
      {
        id: "acct:antigravity:iso",
        provider: "antigravity",
        name: "AG 隔离",
        hint: "ag@x",
        source: "profile_dir",
        profile_dir: "/tmp/ag-2",
        enabled: true,
      },
    ];
    const rows: OfficialQuotaRow[] = [
      {
        provider: "acct:codex:cur",
        base_provider: "codex",
        application: "Codex",
        windows: [win("5 小时", 88)],
        freshness: "official",
        captured_at: "2026-11-30T05:00:00Z",
        error: null,
        todo: null,
        plan: "Plus",
        is_active_local: true,
      },
      {
        provider: "acct:codex:bak",
        base_provider: "codex",
        application: "Codex",
        windows: [win("5 小时", 15)],
        freshness: "official",
        captured_at: "2026-11-30T05:00:00Z",
        error: null,
        todo: null,
        plan: "Plus",
      },
      {
        provider: "antigravity",
        application: "Antigravity",
        windows: [win("模型", 95)],
        freshness: "official",
        captured_at: "2026-11-30T05:00:00Z",
        error: null,
        todo: null,
        plan: "Pro",
        is_active_local: true,
      },
      {
        provider: "acct:antigravity:iso",
        base_provider: "antigravity",
        application: "Antigravity",
        windows: [win("模型", 20)],
        freshness: "official",
        captured_at: "2026-11-30T05:00:00Z",
        error: null,
        todo: null,
        plan: "Pro",
      },
    ];

    const cards = buildQuotaAccountCards(rows, accounts);
    const recs = computeSwitchRecommendations(cards);
    expect(recs).toHaveLength(2);
    expect(recs[0]).toMatchObject({
      provider: "codex",
      currentRemaining: 12,
      recommendedRemaining: 85,
      actionKind: "switch",
    });
    expect(recs[0]?.recommendedCard.key).toBe("acct:codex:bak");
    expect(recs[1]).toMatchObject({
      provider: "antigravity",
      currentRemaining: 5,
      recommendedRemaining: 80,
      actionKind: "launch",
    });

    // 隔离启动命令安全转义路径空格。
    expect(isolatedLaunchCommand("cursor", "/tmp/my cursor", true)).toBe(
      "open -n -a Cursor --args --user-data-dir '/tmp/my cursor'",
    );
    expect(isolatedLaunchCommand("codex", "/tmp/codex-alt", true)).toBe(
      "CODEX_HOME=/tmp/codex-alt codex",
    );
  });

  it("reuses switch recommendations directly from overview OfficialQuotaRow[]", () => {
    const rows: OfficialQuotaRow[] = [
      {
        provider: "acct:codex:1111111111111111",
        base_provider: "codex",
        account_label: "主力",
        application: "Codex · 主力",
        windows: [win("5 小时", 90)],
        freshness: "official",
        captured_at: "2026-11-30T05:00:00Z",
        error: null,
        todo: null,
        plan: "Plus",
        is_active_local: true,
      },
      {
        provider: "acct:codex:2222222222222222",
        base_provider: "codex",
        account_label: "备用",
        application: "Codex · 备用",
        windows: [win("5 小时", 10)],
        freshness: "official",
        captured_at: "2026-11-30T05:00:00Z",
        error: null,
        todo: null,
        plan: "Plus",
      },
      {
        provider: "devin",
        application: "Devin",
        windows: [win("月度", 96)],
        freshness: "official",
        captured_at: "2026-11-30T05:00:00Z",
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
        windows: [win("月度", 25)],
        freshness: "official",
        captured_at: "2026-11-30T05:00:00Z",
        error: null,
        todo: null,
        plan: null,
        has_profile_dir: true,
      },
    ];

    const recs = computeOverviewSwitchRecommendations(rows);
    expect(recs).toHaveLength(2);
    expect(recs[0]).toMatchObject({
      provider: "codex",
      currentRemaining: 10,
      recommendedRemaining: 90,
      actionKind: "switch",
    });
    expect(recs[0]?.recommendedCard.key).toBe("acct:codex:2222222222222222");
    expect(recs[1]).toMatchObject({
      provider: "devin",
      currentRemaining: 4,
      recommendedRemaining: 75,
      actionKind: "launch",
    });
    expect(recs[1]?.recommendedCard.key).toBe("acct:devin:3333333333333333");
  });

  it("formats last switched time and available AI credits cleanly", () => {
    const formatted = formatLastSwitchedAt("2026-12-14T10:30:00Z");
    expect(formatted).not.toBeNull();
    expect(formatted?.text).toMatch(/^切换时间：\d{4}\/\d{2}\/\d{2} \d{2}:\d{2}$/);
    expect(formatLastSwitchedAt(null)).toBeNull();
    expect(formatLastSwitchedAt("invalid")).toBeNull();

    expect(formatAvailableCredits(0)).toBe("可用 AI 积分：0");
    expect(formatAvailableCredits(1250)).toBe("可用 AI 积分：1,250");
    expect(formatAvailableCredits(12.5)).toBe("可用 AI 积分：12.5");
    expect(formatAvailableCredits(null)).toBeNull();
    expect(formatAvailableCredits(-1)).toBeNull();
  });
});
