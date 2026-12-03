import { readdirSync, readFileSync } from "node:fs";
import { afterEach, describe, expect, it } from "vitest";
import { en, zh } from "./messages";
import { setActiveLocale, t } from "./runtime";

const HAN = /[\u4e00-\u9fff]/;
const PLACEHOLDER = /\{(\w+)\}/g;

function names(value: string): string[] {
  return [...value.matchAll(PLACEHOLDER)].map((match) => match[1] ?? "").sort();
}

function sourceFiles(): URL[] {
  const root = new URL("../", import.meta.url);
  const names = readdirSync(root, { recursive: true });
  return names
    .filter((name) => {
      if (!name.endsWith(".ts") && !name.endsWith(".tsx")) return false;
      if (name.endsWith(".d.ts") || name.includes(".test.") || name.includes(".hook.test.")) return false;
      if (name.startsWith("i18n/") || name.includes("/i18n/") || name.startsWith("generated/") || name.includes("/generated/")) {
        return false;
      }
      return true;
    })
    .map((name) => new URL(name, root));
}

function literals(source: string): string[] {
  const found: string[] = [];
  const pattern = /\bt\(\s*(["'`])((?:\\.|(?!\1)[\s\S])*?)\1/g;
  for (const match of source.matchAll(pattern)) {
    const raw = match[2] ?? "";
    if (match[1] === "`" && raw.includes("${")) {
      continue;
    }
    found.push(raw.replace(/\\(["'`\\])/g, "$1"));
  }
  return found;
}

function labelLiterals(source: string): string[] {
  const found: string[] = [];
  const pattern = /\b(?:label|title)\s*:\s*(["'`])((?:\\.|(?!\1)[\s\S])*?)\1/g;
  for (const match of source.matchAll(pattern)) {
    const raw = (match[2] ?? "").replace(/\\(["'`\\])/g, "$1");
    if (HAN.test(raw)) {
      found.push(raw);
    }
  }
  return found;
}

describe("message catalog", () => {
  afterEach(() => {
    setActiveLocale("zh-CN");
  });

  it("keeps English aligned with every Chinese key", () => {
    const zhKeys = Object.keys(zh);
    const enKeys = Object.keys(en);
    expect(enKeys).toEqual(zhKeys);
    for (const key of zhKeys) {
      const value = en[key as keyof typeof en];
      expect(value.trim().length).toBeGreaterThan(0);
      expect(names(value)).toEqual(names(key));
      if (key !== "简体中文" && HAN.test(key)) {
        expect(value, key).not.toMatch(HAN);
      }
    }
  });

  it("covers every t() literal and the weekday marks used without a literal", () => {
    const keys = new Set(Object.keys(zh));
    const missing: string[] = [];
    for (const file of sourceFiles()) {
      const source = readFileSync(file, "utf8");
      for (const key of [...literals(source), ...labelLiterals(source)]) {
        if (!keys.has(key)) {
          missing.push(`${file}: ${key}`);
        }
      }
    }
    expect(missing).toEqual([]);
    for (const key of ["一", "二", "三", "四", "五", "六", "日", "其他"]) {
      expect(keys.has(key), key).toBe(true);
    }
  });

  it("switches overview copy immediately", () => {
    expect(t("概览")).toBe("概览");
    setActiveLocale("en");
    expect(t("概览")).toBe("Overview");
    expect(t("跟随系统")).toBe("Follow system");
    expect(t("简体中文")).toBe("简体中文");
  });
});
