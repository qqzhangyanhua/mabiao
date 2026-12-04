import { describe, expect, it } from "vitest";
import { inspectAlias, normalizeAliasRow } from "./priceAlias";
import type { PriceEntry } from "../types";

function row(
  model: string,
  aliasOf: string | null,
  extras: Partial<PriceEntry> = {},
): PriceEntry {
  return {
    provider: extras.provider === undefined ? null : extras.provider,
    input: extras.input ?? 0,
    output: extras.output ?? 0,
    cache_read: 0,
    cache_creation: 0,
    alias_of: aliasOf,
    ...extras,
    model,
  };
}

function chain(hops: number): PriceEntry[] {
  const rows: PriceEntry[] = [];
  for (let index = 0; index < hops; index += 1) {
    const last = index + 1 === hops;
    rows.push(
      row(`a${index}`, last ? "target" : `a${index + 1}`, {
        provider: index === 0 ? "openrouter" : null,
      }),
    );
  }
  rows.push(row("target", null, { input: 0.5, output: 1 }));
  return rows;
}

describe("inspectAlias", () => {
  it("follows 8 hops onto the concrete target and stops at 9", () => {
    const eight = chain(8);
    const eightStart = eight[0];
    if (!eightStart) {
      throw new Error("chain");
    }
    expect(inspectAlias(eightStart, eight, []).problem).toBeNull();
    expect(inspectAlias(eightStart, eight, []).rates?.input).toBe(0.5);

    const nine = chain(9);
    const nineStart = nine[0];
    if (!nineStart) {
      throw new Error("chain");
    }
    expect(inspectAlias(nineStart, nine, []).problem).toBe("too_long");
    expect(inspectAlias(nineStart, nine, []).rates).toBeNull();
  });

  it("reports a cycle without waiting for the catalog", () => {
    const rows = [row("loop-a", "loop-b", { provider: "openrouter" }), row("loop-b", "loop-a")];
    const start = rows[0];
    if (!start) {
      throw new Error("chain");
    }
    expect(inspectAlias(start, rows, null).problem).toBe("cycle");
  });

  it("does not call a missing target until the catalog has loaded", () => {
    const alias = row("custom", "gpt-4o", { provider: "openrouter" });
    expect(inspectAlias(alias, [alias], null)).toEqual({ problem: null, rates: null });
    expect(inspectAlias(alias, [alias], []).problem).toBe("missing");
  });

  it("uses a user provider-none row instead of an earlier snapshot", () => {
    const alias = row("custom", "gpt-4o", { provider: "openrouter", input: 9 });
    const snapshot = row("gpt-4o", null, { input: 1e-6, origin: "snapshot" });
    const user = row("gpt-4o", null, { input: 4e-6, origin: "user" });
    const seen = inspectAlias(alias, [alias, user], [snapshot]);
    expect(seen.problem).toBeNull();
    expect(seen.rates?.input).toBe(4e-6);
  });

  it("ignores a provider-specific row as a target", () => {
    const alias = row("custom", "gpt-4o", { provider: "openrouter" });
    const specific = row("gpt-4o", null, { provider: "openai", input: 4 });
    expect(inspectAlias(alias, [alias, specific], []).problem).toBe("missing");
  });

  it("treats a blank target as empty", () => {
    const alias = row("custom", "  ", { provider: "openrouter" });
    expect(inspectAlias(alias, [alias], []).problem).toBe("empty");
  });
});

describe("normalizeAliasRow", () => {
  it("clears hand-written rates and trims the target", () => {
    const next = normalizeAliasRow(
      row("custom", "  gpt-4o  ", {
        provider: "openrouter",
        input: 9,
        output: 8,
        cache_creation_1h: 7,
        max_input_tokens: 1,
        service_tiers: { fast: { input: 1, output: 1 } },
      }),
    );
    expect(next).toEqual({
      model: "custom",
      provider: "openrouter",
      input: 0,
      output: 0,
      cache_read: 0,
      cache_creation: 0,
      alias_of: "gpt-4o",
    });
  });

  it("keeps a blank alias so the row does not become a zero-rate manual price", () => {
    expect(normalizeAliasRow(row("custom", "   ")).alias_of).toBe("");
  });
});
