import { describe, expect, it } from "vitest";
import { resolveModelVendor } from "./modelVendor";

describe("resolveModelVendor", () => {
  it("prefers the model name over the provider string", () => {
    expect(resolveModelVendor("gpt-4o", "anthropic")).toBe("openai");
    expect(resolveModelVendor("gemini-2.5-pro", "my-relay")).toBe("google");
    expect(resolveModelVendor("claude-opus-4", "codex_local_access")).toBe("anthropic");
    expect(resolveModelVendor("  GPT-5 ", "anthropic")).toBe("openai");
  });

  it("falls back to the provider string when the model name is not a family", () => {
    expect(resolveModelVendor("not-a-family", "kimi-k2")).toBe("moonshot");
    expect(resolveModelVendor("", "qwen2.5")).toBe("qwen");
    expect(resolveModelVendor("其他", "deepseek-v3")).toBe("deepseek");
    expect(resolveModelVendor("custom/unknown-model", "grok-4")).toBe("xai");
  });

  it("stays unknown when neither side matches", () => {
    expect(resolveModelVendor("not-a-family", "openrouter")).toBe("unknown");
    expect(resolveModelVendor("未知", "未标注")).toBe("unknown");
    expect(resolveModelVendor("custom", null)).toBe("unknown");
  });
});
