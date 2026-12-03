import { describe, expect, it } from "vitest";
import { formatPerMillion, parsePerMillion, perMillionToPerToken, perTokenToPerMillion } from "./priceUnits";

describe("priceUnits", () => {
  it("converts per million token prices to per token", () => {
    expect(perMillionToPerToken(3)).toBe(3e-6);
    expect(perTokenToPerMillion(0.000001)).toBe(1);
    expect(formatPerMillion(0.000001)).toBe("1");
    expect(formatPerMillion(0.000002)).toBe("2");
    expect(formatPerMillion(0)).toBe("0");
    expect(parsePerMillion("3")).toBe(3e-6);
    expect(parsePerMillion("")).toBe(0);
    expect(() => parsePerMillion("nope")).toThrow(/数字/);
  });
});
