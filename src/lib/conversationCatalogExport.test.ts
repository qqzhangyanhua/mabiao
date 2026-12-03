import { describe, expect, it } from "vitest";
import type { ConversationCatalogExportRow } from "../types";
import { CATALOG_EXPORT_HEADERS, catalogExportRows } from "./conversationCatalogExport";

const ROW: ConversationCatalogExportRow = {
  source: "claude",
  session_id: "s-1",
  title: "修排序",
  project: "/repo",
  model: "claude-sonnet",
  started_at: "2026-08-01T00:00:00Z",
  ended_at: "2026-08-01T01:00:00Z",
  total_tokens: 10,
  cost: 0.5,
  unpriced: false,
  ttft_ms: 400,
  tokens_per_second: 100,
};

describe("catalogExportRows", () => {
  it("exports catalog metadata and leaves empty metrics blank", () => {
    expect(CATALOG_EXPORT_HEADERS).not.toContain("正文");
    expect(CATALOG_EXPORT_HEADERS).not.toContain("源文件");
    const [priced, empty] = catalogExportRows([
      ROW,
      {
        ...ROW,
        session_id: "blank",
        cost: null,
        unpriced: true,
        ttft_ms: null,
        tokens_per_second: null,
      },
    ]);
    expect(priced).toEqual([
      "claude",
      "s-1",
      "修排序",
      "/repo",
      "claude-sonnet",
      "2026-08-01T00:00:00Z",
      "2026-08-01T01:00:00Z",
      10,
      0.5,
      "否",
      100,
      400,
    ]);
    expect(empty?.[8]).toBe("");
    expect(empty?.[9]).toBe("是");
    expect(empty?.[10]).toBe("");
    expect(empty?.[11]).toBe("");
  });
});
