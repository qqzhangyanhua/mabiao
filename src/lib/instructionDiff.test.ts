import { describe, expect, it } from "vitest";
import { instructionLineDiff } from "./instructionDiff";

describe("instructionLineDiff", () => {
  it("marks lines that exist only in the backup or only in the current text", () => {
    const rows = instructionLineDiff("keep\nold line\n", "keep\nnew line\n");
    expect(rows).toEqual([
      { kind: "same", text: "keep" },
      { kind: "remove", text: "old line" },
      { kind: "add", text: "new line" },
      { kind: "same", text: "" },
    ]);
  });

  it("compares only the first 400 lines", () => {
    const backup = `${Array.from({ length: 401 }, (_, index) => `b${index}`).join("\n")}\n`;
    const current = `${Array.from({ length: 401 }, (_, index) => `c${index}`).join("\n")}\n`;
    const rows = instructionLineDiff(backup, current);
    expect(rows.at(-1)).toEqual({ kind: "same", text: "… 仅比较前 400 行" });
    expect(rows.some((row) => row.text === "b400" || row.text === "c400")).toBe(false);
    expect(rows.some((row) => row.text === "b399")).toBe(true);
  });
});
