import { describe, expect, it } from "vitest";
import { setActiveLocale, t } from "../i18n";
import type { OfficialQuotaDto } from "../types";
import {
  COPILOT_RESET_TITLE,
  OFFICIAL_QUOTA_EXHAUST_TITLE,
  OFFICIAL_QUOTA_FRESHNESS_STATUS,
  formatQuotaAmount,
  officialQuotaAgeLabel,
  officialQuotaAmountLabel,
  officialQuotaEmptyCopy,
  officialQuotaExhaustLabel,
  officialQuotaFreshnessTitle,
  officialQuotaNotice,
  officialQuotaPlanClass,
  officialQuotaPlanKind,
  officialQuotaRefreshHint,
  officialQuotaResetLabel,
  officialQuotaRowTitle,
  officialQuotaRowTone,
  officialQuotaSettingsAnchor,
  officialQuotaSettingsRefreshNote,
  officialQuotaShowsReset,
  officialQuotaStatusLabel,
  officialQuotaUndetectedNote,
} from "./officialQuotaDisplay";
import { officialQuotaAttributionId } from "./overviewLayout";

const now = Date.parse("2026-08-23T07:20:00.000Z");

describe("officialQuotaAgeLabel", () => {
  it("returns null when capture time is missing or invalid", () => {
    expect(officialQuotaAgeLabel(null, now)).toBeNull();
    expect(officialQuotaAgeLabel("not-a-date", now)).toBeNull();
  });

  it("uses relative time from the capture stamp", () => {
    expect(officialQuotaAgeLabel("2026-08-23T07:17:00.000Z", now)).toBe("3 分钟前");
    expect(officialQuotaAgeLabel("2026-08-23T07:20:20.000Z", now)).toBe("刚刚");
  });
});

describe("officialQuotaFreshnessTitle", () => {
  it("explains official as a fresh snapshot, not a quota reset", () => {
    expect(officialQuotaFreshnessTitle("official", "2026-08-23T07:17:00.000Z", 10)).toContain(
      "10 分钟内视为新鲜",
    );
  });

  it("explains stale as a cache timeout", () => {
    const title = officialQuotaFreshnessTitle("stale", "2026-08-23T07:00:00.000Z", 10);
    expect(title).toContain("已过期指缓存超时，不是额度用完");
    expect(title).toContain("10 分钟");
  });

  it("keeps unavailable without a capture clock", () => {
    expect(officialQuotaFreshnessTitle("unavailable", null, 10)).toBe("尚未取到官方额度");
  });

  it("explains a failed fetch with cached numbers as last success", () => {
    expect(
      officialQuotaFreshnessTitle("official", "2026-08-23T07:17:00.000Z", 10, "HTTP 500", true),
    ).toContain("上次取数失败");
  });

  it("explains a failed fetch without cache as a hard miss", () => {
    expect(officialQuotaFreshnessTitle("unavailable", null, 10, "HTTP 500", false)).toBe(
      "取数失败，暂无可用缓存",
    );
  });
});

describe("officialQuotaRefreshHint", () => {
  it("states the refresh interval and stale threshold together", () => {
    expect(officialQuotaRefreshHint(10)).toBe(
      "菜单栏每 5 分钟自动刷新 · 超过 10 分钟未更新标为过期（指缓存）",
    );
  });
});

describe("officialQuotaSettingsAnchor", () => {
  it("sends a missing custom credential to the custom provider settings", () => {
    expect(officialQuotaSettingsAnchor("custom:abc")).toBe("settings-custom-quota");
    expect(officialQuotaSettingsAnchor("claude")).toBe("settings-official-quota");
    expect(officialQuotaSettingsAnchor("acct:claude:ab12")).toBe("settings-official-quota");
  });
});

describe("officialQuotaShowsReset", () => {
  it("hides the unknown-reset line for a pure balance window", () => {
    expect(
      officialQuotaShowsReset({
        kind: "balance",
        used_percent: null,
        resets_at: null,
        remaining_amount: 3,
      }),
    ).toBe(false);
    expect(
      officialQuotaShowsReset({
        kind: "session_5h",
        used_percent: 10,
        resets_at: null,
      }),
    ).toBe(true);
  });
});

describe("officialQuotaSettingsRefreshNote", () => {
  it("says when the snapshot is taken and what stale means", () => {
    expect(officialQuotaSettingsRefreshNote(10)).toContain("菜单栏每 5 分钟自动再刷");
    expect(officialQuotaSettingsRefreshNote(10)).toContain("仍显示上次数字");
  });
});

describe("officialQuotaUndetectedNote", () => {
  it("names missing accounts with the same labels as 配置显示", () => {
    expect(officialQuotaUndetectedNote([])).toBeNull();
    expect(officialQuotaUndetectedNote(["claude", "codex"])).toBe(
      "未检测到本机登录态、暂不显示：Claude Code、Codex。登录对应客户端后会自动出现。",
    );
  });
});

describe("officialQuotaEmptyCopy", () => {
  it("explains loading, undetected accounts, and all-hidden separately", () => {
    expect(officialQuotaEmptyCopy(null).title).toBe("正在读取官方额度…");
    const undetected = officialQuotaEmptyCopy({
      rows: [],
      alerts_enabled: true,
      stale_after_minutes: 10,
      undetected: ["claude"],
      hidden_providers: [],
    } satisfies OfficialQuotaDto);
    expect(undetected.title).toBe("暂无已登录的官方额度账号");
    expect(undetected.hint).toContain("Claude Code");
    const hidden = officialQuotaEmptyCopy({
      rows: [],
      alerts_enabled: true,
      stale_after_minutes: 10,
      undetected: [],
      hidden_providers: ["claude"],
    } satisfies OfficialQuotaDto);
    expect(hidden.title).toBe("所选账号均已隐藏");
  });
});

describe("OFFICIAL_QUOTA_FRESHNESS_STATUS", () => {
  it("keeps the three visible labels", () => {
    expect(OFFICIAL_QUOTA_FRESHNESS_STATUS).toEqual({
      official: "官方",
      stale: "已过期",
      unavailable: "暂无",
    });
  });
});

describe("officialQuotaStatusLabel", () => {
  it("keeps freshness labels when the last fetch succeeded", () => {
    expect(officialQuotaStatusLabel({ freshness: "official", error: null, windows: [] })).toBe(
      "官方",
    );
    expect(officialQuotaStatusLabel({ freshness: "stale", error: null, windows: [] })).toBe(
      "已过期",
    );
    expect(officialQuotaStatusLabel({ freshness: "unavailable", error: null, windows: [] })).toBe(
      "暂无",
    );
  });

  it("relabels a failed fetch with cached numbers as last success", () => {
    expect(
      officialQuotaStatusLabel({
        freshness: "official",
        error: "HTTP 500",
        windows: { length: 1 },
      }),
    ).toBe("上次成功");
  });

  it("relabels a failed fetch without cache as failure", () => {
    expect(
      officialQuotaStatusLabel({ freshness: "official", error: "HTTP 500", windows: [] }),
    ).toBe("失败");
  });

  it("translates freshness badges, window names, and tooltips", () => {
    setActiveLocale("en");
    try {
      expect(officialQuotaStatusLabel({ freshness: "official", error: null, windows: [] })).toBe(
        "Official",
      );
      expect(officialQuotaStatusLabel({ freshness: "stale", error: null, windows: [] })).toBe(
        "Expired",
      );
      expect(
        officialQuotaStatusLabel({ freshness: "unavailable", error: null, windows: [] }),
      ).toBe("None");
      expect(t("5 小时")).toBe("5 hours");
      expect(t("7 天")).toBe("7 days");
      expect(t("预算")).toBe("Budget");
      expect(t("按需")).toBe("On demand");
      expect(t("余额")).toBe("Balance");
      expect(t("日额度")).toBe("Daily quota");
      expect(t("周额度")).toBe("Weekly quota");
      expect(t(OFFICIAL_QUOTA_EXHAUST_TITLE)).toBe(
        "Estimated from the last two official snapshots, not a time the vendor published",
      );
      expect(officialQuotaResetLabel("copilot", "2026-06-01T00:00:00Z").title).toBe(
        "GitHub resets at 00:00:00 UTC on the 1st of each month, not at local midnight",
      );
    } finally {
      setActiveLocale("zh-CN");
    }
  });
});

describe("officialQuotaRowTone", () => {
  it("does not keep the official green when the latest fetch failed", () => {
    expect(officialQuotaRowTone({ freshness: "official", error: "HTTP 500" })).toBe("warn");
  });

  it("keeps green only for a fresh snapshot without error", () => {
    expect(officialQuotaRowTone({ freshness: "official", error: null })).toBe("ok");
    expect(officialQuotaRowTone({ freshness: "stale", error: null })).toBe("warn");
    expect(officialQuotaRowTone({ freshness: "unavailable", error: null })).toBe("idle");
  });

  it("is not warn solely because a missing-secret todo cleared a cached error", () => {
    const cleared = {
      freshness: "official" as const,
      error: null,
      todo: "登录凭证还没保存，请在设置页重新导入",
      windows: { length: 1 },
    };
    expect(officialQuotaStatusLabel(cleared)).toBe("官方");
    expect(officialQuotaStatusLabel(cleared)).not.toBe("失败");
    expect(officialQuotaRowTone(cleared)).toBe("ok");
    expect(officialQuotaNotice(cleared)).toEqual({
      kind: "todo",
      text: cleared.todo,
    });
  });
});

describe("formatQuotaAmount", () => {
  it("uses the currency symbol when it knows one", () => {
    expect(formatQuotaAmount(19, "USD")).toBe("$19.00");
    expect(formatQuotaAmount(50, "cny")).toBe("¥50.00");
  });

  it("falls back to a trailing code for currencies without a symbol", () => {
    expect(formatQuotaAmount(19, "SGD")).toBe("19.00 SGD");
  });

  it("drops the money marker entirely when the currency is missing", () => {
    expect(formatQuotaAmount(19, null)).toBe("19.00");
  });

  it("drops the cents once the number is large enough not to need them", () => {
    expect(formatQuotaAmount(1234.56, "USD")).toBe("$1,235");
  });
});

describe("officialQuotaExhaustLabel", () => {
  const now = Date.parse("2026-09-01T12:18:00.000Z");

  it("returns null when there is no estimate yet", () => {
    expect(officialQuotaExhaustLabel(null, now)).toBeNull();
  });

  it("labels a full window without a clock", () => {
    expect(officialQuotaExhaustLabel({ kind: "exhausted", at: null }, now)).toBe("已打满");
  });

  it("labels a rate that misses the reset as an estimate, not a clock", () => {
    expect(officialQuotaExhaustLabel({ kind: "will_not_hit", at: null }, now)).toBe(
      "本窗估计打不满",
    );
  });

  it("labels a future hit as 预计撞线", () => {
    expect(
      officialQuotaExhaustLabel({ kind: "hits", at: "2026-09-01T12:50:00.000Z" }, now),
    ).toMatch(/^预计 .+ 撞线$/);
  });

  it("labels a past hit as already due", () => {
    expect(officialQuotaExhaustLabel({ kind: "hits", at: "2026-09-01T12:10:00.000Z" }, now)).toBe(
      "预计已撞线",
    );
  });

  it("keeps the disclaimer off the progress bar copy", () => {
    expect(OFFICIAL_QUOTA_EXHAUST_TITLE).toContain("估计");
    expect(OFFICIAL_QUOTA_EXHAUST_TITLE).toContain("不是官方给出的时间");
  });
});

describe("officialQuotaAmountLabel", () => {
  it("shows used against the limit when both are known", () => {
    expect(officialQuotaAmountLabel({ used_amount: 19, limit_amount: 50, currency: "USD" })).toBe(
      "已用 $19.00 / 共 $50.00",
    );
  });

  it("degrades to used-only when there is no limit", () => {
    expect(officialQuotaAmountLabel({ used_amount: 19, limit_amount: null, currency: "USD" })).toBe(
      "已用 $19.00",
    );
  });

  it("degrades to limit-only when only the cap came back", () => {
    expect(officialQuotaAmountLabel({ used_amount: null, limit_amount: 50, currency: "USD" })).toBe(
      "共 $50.00",
    );
  });

  it("degrades to bare numbers when the currency is missing", () => {
    expect(officialQuotaAmountLabel({ used_amount: 19, limit_amount: 50, currency: null })).toBe(
      "已用 19.00 / 共 50.00",
    );
  });

  it("returns null when there is no money to show, so the row skips that line", () => {
    expect(
      officialQuotaAmountLabel({ used_amount: null, limit_amount: null, currency: "USD" }),
    ).toBeNull();
  });

  it("shows a remaining balance without turning it into used spend", () => {
    expect(
      officialQuotaAmountLabel({
        used_amount: null,
        limit_amount: null,
        currency: "CNY",
        remaining_amount: 12.5,
      }),
    ).toBe("剩余 ¥12.50");
  });
});

describe("officialQuotaPlanKind", () => {
  it("marks Ultra and SuperGrok Heavy as flagship", () => {
    expect(officialQuotaPlanKind("Ultra")).toBe("flagship");
    expect(officialQuotaPlanKind("SuperGrok Heavy")).toBe("flagship");
    expect(officialQuotaPlanClass("Ultra")).toBe("official-quota-plan is-flagship");
  });

  it("marks Pro as bronze and leaves Pro+ on silver", () => {
    expect(officialQuotaPlanKind("Pro")).toBe("bronze");
    expect(officialQuotaPlanClass("Pro")).toBe("official-quota-plan is-bronze");
    expect(officialQuotaPlanKind("Pro+")).toBe("paid");
  });

  it("keeps other paid plans on the quieter paid tone", () => {
    expect(officialQuotaPlanKind("SuperGrok")).toBe("paid");
    expect(officialQuotaPlanKind("Enterprise")).toBe("paid");
  });

  it("dims free-tier labels", () => {
    expect(officialQuotaPlanKind("Free")).toBe("free");
    expect(officialQuotaPlanKind("X Basic")).toBe("free");
  });
});

describe("officialQuotaNotice", () => {
  it("treats a missing secret as a todo, not a fetch error", () => {
    expect(
      officialQuotaNotice({
        todo: "未配置密钥，请在设置页重新填写",
        error: null,
        windows: [],
      }),
    ).toEqual({ kind: "todo", text: "未配置密钥，请在设置页重新填写" });
  });

  it("folds a fetch failure with cached windows into a brief cache notice without inline retry", () => {
    expect(
      officialQuotaNotice({
        todo: null,
        error: "HTTP 502 Bad Gateway: upstream timeout",
        windows: { length: 2 },
      }),
    ).toEqual({
      kind: "error",
      summary: "刷新失败，当前展示上次缓存",
      detail: "HTTP 502 Bad Gateway: upstream timeout",
      canRetryInline: false,
    });
  });

  it("folds a fetch failure without cached windows into a failure notice with inline retry", () => {
    expect(
      officialQuotaNotice({
        todo: null,
        error: "密钥无效或已失效，请在设置页更新密钥",
        windows: [],
      }),
    ).toEqual({
      kind: "error",
      summary: "取数失败",
      detail: "密钥无效或已失效，请在设置页更新密钥",
      canRetryInline: true,
    });
  });

  it("prefers the todo when both are present regardless of cached windows", () => {
    expect(
      officialQuotaNotice({
        todo: "未配置密钥，请在设置页重新填写",
        error: "网络不通，连不上这个地址",
        windows: { length: 1 },
      }),
    ).toEqual({ kind: "todo", text: "未配置密钥，请在设置页重新填写" });
    expect(
      officialQuotaNotice({
        todo: "未配置密钥，请在设置页重新填写",
        error: "网络不通，连不上这个地址",
        windows: [],
      }),
    ).toEqual({ kind: "todo", text: "未配置密钥，请在设置页重新填写" });
  });

  it("returns null when there is nothing to say", () => {
    expect(officialQuotaNotice({ todo: null, error: null, windows: [] })).toBeNull();
  });
});

describe("officialQuotaResetLabel", () => {
  it("labels Copilot resets as UTC midnight, not the local clock", () => {
    const reset = officialQuotaResetLabel("copilot", "2026-09-01T00:00:00Z");
    expect(reset.text).toBe("重置 2026-09-01 00:00:00 UTC");
    expect(reset.title).toBe(COPILOT_RESET_TITLE);
    expect(officialQuotaResetLabel("copilot", "2026-09-01T00:00:00Z", true).text).toBe(
      "重置 09-01 00:00 UTC",
    );
  });

  it("keeps other providers on the local clock", () => {
    const reset = officialQuotaResetLabel("claude", "2026-08-22T04:00:00Z");
    expect(reset.text.startsWith("重置 ")).toBe(true);
    expect(reset.text).not.toContain("UTC");
    expect(officialQuotaResetLabel("claude", null).text).toBe("重置时间未知");
  });

  it("follows the acct slug, and base_provider, for Copilot UTC copy", () => {
    const reset = officialQuotaResetLabel("acct:copilot:ab12", "2026-09-01T00:00:00Z");
    expect(reset.text).toBe("重置 2026-09-01 00:00:00 UTC");
    expect(reset.title).toBe(COPILOT_RESET_TITLE);
    const claude = officialQuotaResetLabel("acct:claude:ab12", "2026-09-01T00:00:00Z");
    expect(claude.text).not.toContain("UTC");
    expect(claude.title).not.toBe(COPILOT_RESET_TITLE);
    const attributed = officialQuotaResetLabel(
      officialQuotaAttributionId({ provider: "acct:codex:ab12", base_provider: "copilot" }),
      "2026-09-01T00:00:00Z",
    );
    expect(attributed.text).toBe("重置 2026-09-01 00:00:00 UTC");
    expect(attributed.title).toBe(COPILOT_RESET_TITLE);
  });
});

describe("officialQuotaRowTitle", () => {
  it("keeps the provider display name when there is no account label", () => {
    expect(
      officialQuotaRowTitle({
        provider: "claude",
        application: "Claude",
      }),
    ).toBe("Claude");
    expect(
      officialQuotaRowTitle({
        provider: "grok",
        application: "Grok",
      }),
    ).toBe("Grok");
    expect(
      officialQuotaRowTitle({
        provider: "copilot",
        application: "Copilot",
      }),
    ).toBe("Copilot");
  });

  it("uses the application Rust already built and does not add a local mark", () => {
    expect(
      officialQuotaRowTitle({
        provider: "acct:codex:ab12",
        application: "Codex · 工作号",
        base_provider: "claude",
        account_label: "别再用来拼标题",
      }),
    ).toBe("Codex · 工作号");
    expect(
      officialQuotaRowTitle({
        provider: "acct:codex:ab12",
        application: "Codex · 工作号",
        base_provider: "claude",
        account_label: "别再用来拼标题",
        is_active_local: true,
      }),
    ).toBe("Codex · 工作号");
    expect(
      officialQuotaRowTitle({
        provider: "claude",
        application: "Claude",
        account_label: "   ",
        is_active_local: true,
      }),
    ).toBe("Claude");
    expect(
      officialQuotaRowTitle({
        provider: "grok",
        application: "Grok",
        is_active_local: true,
      }),
    ).toBe("Grok");
    expect(
      officialQuotaRowTitle({
        provider: "claude",
        application: "Claude",
      }),
    ).toBe("Claude");
  });
});
