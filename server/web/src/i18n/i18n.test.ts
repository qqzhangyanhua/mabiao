import { describe, expect, it } from "vitest";
import { ApiError } from "../api/client";
import { catalogOf } from "./catalog";
import { readLocale, writeLocale } from "./locale";
import { translateError } from "./translate";

describe("readLocale", () => {
  it("keeps a saved preference over the browser language", () => {
    writeLocale("en");
    expect(readLocale()).toBe("en");
    writeLocale("zh-CN");
    expect(readLocale()).toBe("zh-CN");
  });

  it("follows the browser when nothing is saved", () => {
    localStorage.removeItem("mabiao.web.locale");
    const original = Object.getOwnPropertyDescriptor(window.navigator, "language");
    Object.defineProperty(window.navigator, "language", { configurable: true, value: "zh-Hans" });
    expect(readLocale()).toBe("zh-CN");
    Object.defineProperty(window.navigator, "language", { configurable: true, value: "en-US" });
    expect(readLocale()).toBe("en");
    if (original) Object.defineProperty(window.navigator, "language", original);
  });
});

describe("translateError", () => {
  const zh = catalogOf("zh-CN");
  const en = catalogOf("en");

  it("keeps the server Chinese message and maps English by reason", () => {
    const error = new ApiError(400, "invalid_payload", "密码至少 8 个字符", "password_too_short");
    expect(translateError(error, zh, "zh-CN")).toBe("密码至少 8 个字符");
    expect(translateError(error, en, "en")).toBe(en.errors.password_too_short);
    expect(translateError(error, en, "en")).not.toContain("密码");
  });

  it("does not replace a coarse Chinese message with a more specific reason", () => {
    const error = new ApiError(403, "forbidden", "只能查看自己的数据");
    expect(translateError(error, zh, "zh-CN")).toBe("只能查看自己的数据");
    expect(translateError(error, en, "en")).toBe(en.errors.forbidden);
  });

  it("maps a merged project and a priced id without collapsing them to not found", () => {
    const merged = new ApiError(404, "not_found", "项目已被合并到别的项目", "project_merged_away");
    expect(translateError(merged, zh, "zh-CN")).toBe("项目已被合并到别的项目");
    expect(translateError(merged, en, "en")).toBe(en.errors.project_merged_away);
    expect(translateError(merged, en, "en")).not.toBe(en.errors.not_found);

    const missing = new ApiError(404, "not_found", "项目 42 不存在", "project_id_not_found");
    expect(translateError(missing, en, "en")).toBe("Project 42 was not found");
    const again = new ApiError(409, "conflict", "项目 7 已被合并过", "project_id_already_merged");
    expect(translateError(again, en, "en")).toBe("Project 7 was already merged");
    const price = new ApiError(404, "not_found", "团队价目不存在", "team_price_not_found");
    expect(translateError(price, en, "en")).toBe(en.errors.team_price_not_found);
  });
});

describe("context tiers", () => {
  it("does not call disk or cache evidence injected original text", () => {
    for (const locale of ["zh-CN", "en"] as const) {
      const tier = catalogOf(locale).context.tier;
      expect(tier.on_disk).not.toBe(tier.injected);
      expect(tier.cached).not.toBe(tier.injected);
      expect(tier.on_disk.includes(tier.injected)).toBe(false);
      expect(tier.cached.includes(tier.injected)).toBe(false);
    }
    expect(catalogOf("zh-CN").context.tier.on_disk).toBe("磁盘可能生效（非当时注入）");
    expect(catalogOf("zh-CN").context.tier.cached).toBe("来自缓存，无原文");
    expect(catalogOf("en").context.tier.on_disk).toBe("May apply from disk (not injected at the time)");
    expect(catalogOf("en").context.tier.cached).toBe("From cache, no original text");
  });
});
