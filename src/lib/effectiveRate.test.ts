import { describe, expect, it } from "vitest";
import { effectiveRate } from "./effectiveRate";

describe("effectiveRate", () => {
  it("uses priced tokens as the denominator", () => {
    const full = effectiveRate({
      cost: 6,
      priced_tokens: 1_000_000,
      total_tokens: 1_000_000,
      unpriced: false,
    });
    expect(full.rate).toBe(6);
    expect(full.text).toBe("$6.00");
    expect(full.title).toBeUndefined();

    const partial = effectiveRate({
      cost: 4,
      priced_tokens: 500_000,
      total_tokens: 1_000_000,
      unpriced: true,
    });
    expect(partial.rate).toBe(8);
    expect(partial.text).toBe("$8.00*");
    expect(partial.title).toBe("按已定价 50.0% Token 计算");
  });

  it("shows an em dash when priced tokens or cost are missing", () => {
    expect(
      effectiveRate({ cost: 3, priced_tokens: 0, total_tokens: 100, unpriced: true }).text,
    ).toBe("—");
    expect(
      effectiveRate({ cost: null, priced_tokens: 100, total_tokens: 100, unpriced: false }),
    ).toEqual({ rate: null, text: "—", title: undefined });
  });

  it("shows $0.00 when the priced cost is zero", () => {
    expect(
      effectiveRate({ cost: 0, priced_tokens: 1_000_000, total_tokens: 1_000_000, unpriced: false }),
    ).toEqual({ rate: 0, text: "$0.00", title: undefined });
  });

  it("marks a star when any row is unpriced, even if every token is priced", () => {
    const shown = effectiveRate({
      cost: 2,
      priced_tokens: 1_000_000,
      total_tokens: 1_000_000,
      unpriced: true,
    });
    expect(shown.text).toBe("$2.00*");
    expect(shown.title).toBe("按已定价 100.0% Token 计算");
  });

  it("exports the same text the screen shows for a half-priced row", () => {
    const shown = effectiveRate({
      cost: 2,
      priced_tokens: 500_000,
      total_tokens: 1_000_000,
      unpriced: true,
    });
    expect(shown.text).toBe("$4.00*");
    expect(shown.title).toBe("按已定价 50.0% Token 计算");
  });
});
