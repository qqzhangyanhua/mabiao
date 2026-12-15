import { describe, expect, it } from "vitest";
import type { SessionTrashEligibility, SessionTrashTargetRef } from "../types";
import {
  formatSkippedSummary,
  formatTrashBytes,
  LOW_TOKEN_PRESETS,
  rowTrashEligibility,
  sessionTrashKey,
  togglePageSelection,
  trashStatusLabel,
} from "./sessionTrash";

describe("sessionTrash pure helpers", () => {
  it("exposes the four required low-token presets", () => {
    expect(LOW_TOKEN_PRESETS.map((p) => [p.label, p.maxTokens])).toEqual([
      ["<10k", 10_000],
      ["<20k", 20_000],
      ["<50k", 50_000],
      ["<100k", 100_000],
    ]);
  });

  it("builds stable keys even when session_id contains colons", () => {
    const key = sessionTrashKey({ source: "claude", session_id: "a:b:c" });
    expect(key).toBe("claude\u0000a:b:c");
    expect(key).not.toBe(sessionTrashKey({ source: "claude:a", session_id: "b:c" }));
  });

  it("disables readonly DB sources, missing files, and live active/locked rows", () => {
    const disabledReasons = {
      opencode: "OpenCode 属于只读数据库型来源，不支持移入回收站",
      cursor_agent: "Cursor Agent 属于只读数据库型来源，不支持移入回收站",
    };
    const inspected = new Map<string, SessionTrashEligibility>([
      [
        sessionTrashKey({ source: "codex", session_id: "active-1" }),
        {
          source: "codex",
          session_id: "active-1",
          eligible: false,
          skip_reason: "active_write",
          reason_text: "目标会话在最近 60 秒内仍有活跃写入",
        },
      ],
    ]);

    expect(
      rowTrashEligibility(
        { source: "opencode", session_id: "oc-1", file_available: true },
        disabledReasons,
        inspected,
      ),
    ).toEqual({
      eligible: false,
      reason: "OpenCode 属于只读数据库型来源，不支持移入回收站",
    });

    expect(
      rowTrashEligibility(
        { source: "claude", session_id: "gone-1", file_available: false },
        disabledReasons,
        inspected,
      ),
    ).toEqual({
      eligible: false,
      reason: "原始会话文件已不存在，无法移入回收站",
    });

    expect(
      rowTrashEligibility(
        { source: "codex", session_id: "active-1", file_available: true },
        disabledReasons,
        inspected,
      ),
    ).toEqual({
      eligible: false,
      reason: "目标会话在最近 60 秒内仍有活跃写入",
    });

    expect(
      rowTrashEligibility(
        { source: "claude", session_id: "ok-1", file_available: true },
        disabledReasons,
        inspected,
      ),
    ).toEqual({
      eligible: true,
      reason: null,
    });
  });

  it("toggles only eligible rows on the current page and deselects them when all are selected", () => {
    const disabledReasons = { opencode: "只读数据库型来源" };
    const inspected = new Map<string, SessionTrashEligibility>();
    const rows = [
      { source: "claude", session_id: "c1", file_available: true },
      { source: "opencode", session_id: "o1", file_available: true },
      { source: "codex", session_id: "x1", file_available: true },
    ];
    const start = new Map<string, SessionTrashTargetRef>([
      [sessionTrashKey({ source: "claude", session_id: "other-page" }), { source: "claude", session_id: "other-page" }],
    ]);

    const selected = togglePageSelection(start, rows, disabledReasons, inspected);
    expect([...selected.values()].map((item) => item.session_id)).toEqual(["other-page", "c1", "x1"]);

    const deselected = togglePageSelection(selected, rows, disabledReasons, inspected);
    expect([...deselected.values()].map((item) => item.session_id)).toEqual(["other-page"]);
  });

  it("formats skipped counts summary, byte sizes, and trash status labels", () => {
    expect(
      formatSkippedSummary({
        readonly_database: 0,
        no_standalone_files: 0,
        active_write: 0,
        locked: 0,
        file_unavailable: 0,
        shared_file: 0,
        other: 0,
      }),
    ).toBeNull();

    const summary = formatSkippedSummary({
      readonly_database: 2,
      no_standalone_files: 1,
      active_write: 3,
      locked: 1,
      file_unavailable: 0,
      shared_file: 1,
      other: 0,
    });
    expect(summary).toContain("3");
    expect(summary).toContain("2");
    expect(summary).toContain("1");

    expect(formatTrashBytes(512)).toBe("512 B");
    expect(formatTrashBytes(2048)).toBe("2.0 KB");
    expect(formatTrashBytes(3 * 1024 * 1024)).toBe("3.0 MB");

    expect(trashStatusLabel("ready")).toBe("可恢复");
    expect(trashStatusLabel("partial_rollback")).toBe("部分回滚（可继续恢复）");
  });
});
