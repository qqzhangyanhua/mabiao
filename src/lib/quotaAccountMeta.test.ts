import { describe, expect, it } from "vitest";
import { OFFICIAL_QUOTA_PROVIDER_IDS } from "./overviewLayout";
import {
  accountSourceLabel,
  addTabOptionsForProvider,
  builtinQuotaProviderOf,
  defaultAddTabForProvider,
  nextAddTabOnProviderChange,
  QUOTA_ACCOUNT_PROVIDER_ORDER,
  supportsInPlaceSwitch,
  switchActionLabel,
} from "./quotaAccountMeta";

describe("quotaAccountMeta", () => {
  it("keeps the exact builtin official quota provider set with codex first", () => {
    expect(QUOTA_ACCOUNT_PROVIDER_ORDER[0]).toBe("codex");
    expect(new Set(QUOTA_ACCOUNT_PROVIDER_ORDER)).toEqual(new Set(OFFICIAL_QUOTA_PROVIDER_IDS));
    expect(QUOTA_ACCOUNT_PROVIDER_ORDER).toHaveLength(OFFICIAL_QUOTA_PROVIDER_IDS.length);
  });

  it("defaults codex, copilot, and antigravity to oauth tab and other providers to local tab", () => {
    expect(defaultAddTabForProvider("codex")).toBe("oauth");
    expect(defaultAddTabForProvider("copilot")).toBe("oauth");
    expect(defaultAddTabForProvider("antigravity")).toBe("oauth");
    expect(defaultAddTabForProvider("claude")).toBe("local");
    expect(defaultAddTabForProvider("grok")).toBe("local");
    expect(addTabOptionsForProvider("antigravity").map((opt) => opt.value)).toEqual([
      "oauth",
      "local",
      "paste",
      "profile",
    ]);
    expect(addTabOptionsForProvider("antigravity")[0]?.label).toBe("浏览器登录");
    expect(accountSourceLabel("oauth", "antigravity")).toBe("Google 授权");
    expect(supportsInPlaceSwitch("antigravity")).toBe(true);
    expect(switchActionLabel("antigravity")).toBe("切换 AGY");
    expect(addTabOptionsForProvider("claude").map((opt) => opt.value)).toEqual([
      "local",
      "paste",
      "profile",
    ]);
  });

  it("switches smoothly between oauth and local while preserving paste or profile tabs", () => {
    expect(nextAddTabOnProviderChange("oauth", "claude")).toBe("local");
    expect(nextAddTabOnProviderChange("local", "codex")).toBe("oauth");
    expect(nextAddTabOnProviderChange("paste", "claude")).toBe("paste");
    expect(nextAddTabOnProviderChange("paste", "codex")).toBe("paste");
    expect(nextAddTabOnProviderChange("profile", "copilot")).toBe("profile");
  });

  it("resolves builtin provider for builtin and managed account rows while ignoring custom rows", () => {
    expect(builtinQuotaProviderOf({ provider: "codex" })).toBe("codex");
    expect(
      builtinQuotaProviderOf({ provider: "acct:codex:0123456789abcdef", base_provider: "codex" }),
    ).toBe("codex");
    expect(builtinQuotaProviderOf({ provider: "acct:grok:abcdef0123456789" })).toBe("grok");
    expect(builtinQuotaProviderOf({ provider: "custom:a3f9c1" })).toBeNull();
  });
});
