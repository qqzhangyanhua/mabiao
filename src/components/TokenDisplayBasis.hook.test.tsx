import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it } from "vitest";
import { loadTokenDisplayBasis, saveTokenDisplayBasis, type TokenDisplayBasis } from "../lib/tokenDisplayBasis";
import { ConversationCatalogRow } from "./ConversationCatalogRow";
import { TokenDisplayBasisProvider, TokenDisplayBasisSwitch } from "./TokenDisplayBasis";

function SwitchHarness({ initial = "with_cache" as TokenDisplayBasis }) {
  const [basis, setBasis] = useState<TokenDisplayBasis>(initial);
  return (
    <TokenDisplayBasisProvider basis={basis}>
      <TokenDisplayBasisSwitch basis={basis} onChange={setBasis} />
      <table>
        <tbody>
      <ConversationCatalogRow
        row={{
          source: "claude",
          session_id: "s1",
          title: "cache session",
          project: "app",
          model: "opus",
          started_at: "2026-08-05T00:00:00Z",
          ended_at: "2026-08-05T01:00:00Z",
          source_file: "session.jsonl",
          source_files: ["session.jsonl"],
          capabilities: [],
          support_status: "ready",
          file_available: true,
          total_tokens: 1000,
          non_cache_tokens: 100,
          cost: 1,
          unpriced: false,
        }}
        maxTotal={1000}
        onOpen={() => undefined}
        onSummarize={() => undefined}
        onViewSummary={() => undefined}
      />
        </tbody>
      </table>
    </TokenDisplayBasisProvider>
  );
}

describe("token display basis switch", () => {
  afterEach(() => {
    cleanup();
  });
  it("starts on with cache and switches the catalog token to the non-cache value", () => {
    render(<SwitchHarness />);
    expect(screen.getByRole("button", { name: "含缓存" }).getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByText("1,000")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "不含缓存" }));
    expect(screen.getByRole("button", { name: "不含缓存" }).getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByText("100")).toBeTruthy();
  });

  it("shows the persisted without-cache number", () => {
    const stored = new Map<string, string>();
    const storage: Storage = {
      get length() {
        return stored.size;
      },
      clear() {
        stored.clear();
      },
      getItem: (key) => stored.get(key) ?? null,
      key: (index) => [...stored.keys()][index] ?? null,
      removeItem(key) {
        stored.delete(key);
      },
      setItem(key, value) {
        stored.set(key, value);
      },
    };
    saveTokenDisplayBasis("without_cache", storage);
    expect(loadTokenDisplayBasis(storage)).toBe("without_cache");
    render(<SwitchHarness initial={loadTokenDisplayBasis(storage)} />);
    expect(screen.getByText("100")).toBeTruthy();
    expect(screen.queryByText("1,000")).toBeNull();
  });
});
