import { t } from "../i18n/index";
export type InstructionDiffKind = "same" | "add" | "remove";

export type InstructionDiffLine = {
  kind: InstructionDiffKind;
  text: string;
};

const LINE_CAP = 400;

/** 按行比较备份与当前正文。超过 400 行的两侧都只保留前 400 行。 */
export function instructionLineDiff(backup: string, current: string): InstructionDiffLine[] {
  const left = takeLines(backup);
  const right = takeLines(current);
  const rows = diffLines(left.lines, right.lines);
  if (left.truncated || right.truncated) {
    rows.push({ kind: "same", text: t("… 仅比较前 400 行") });
  }
  return rows;
}

function takeLines(text: string): { lines: string[]; truncated: boolean } {
  const lines = text.split("\n");
  if (lines.length <= LINE_CAP) {
    return { lines, truncated: false };
  }
  return { lines: lines.slice(0, LINE_CAP), truncated: true };
}

function diffLines(left: string[], right: string[]): InstructionDiffLine[] {
  const scores = lcsScores(left, right);
  const rows: InstructionDiffLine[] = [];
  let i = 0;
  let j = 0;
  while (i < left.length && j < right.length) {
    if (left[i] === right[j]) {
      rows.push({ kind: "same", text: left[i] ?? "" });
      i += 1;
      j += 1;
    } else if ((scores[i + 1]?.[j] ?? 0) >= (scores[i]?.[j + 1] ?? 0)) {
      rows.push({ kind: "remove", text: left[i] ?? "" });
      i += 1;
    } else {
      rows.push({ kind: "add", text: right[j] ?? "" });
      j += 1;
    }
  }
  while (i < left.length) {
    rows.push({ kind: "remove", text: left[i] ?? "" });
    i += 1;
  }
  while (j < right.length) {
    rows.push({ kind: "add", text: right[j] ?? "" });
    j += 1;
  }
  return rows;
}

function lcsScores(left: string[], right: string[]): number[][] {
  const scores = Array.from({ length: left.length + 1 }, () =>
    new Array<number>(right.length + 1).fill(0),
  );
  for (let i = left.length - 1; i >= 0; i -= 1) {
    for (let j = right.length - 1; j >= 0; j -= 1) {
      const next = left[i] === right[j] ? (scores[i + 1]?.[j + 1] ?? 0) + 1 : 0;
      const down = scores[i + 1]?.[j] ?? 0;
      const across = scores[i]?.[j + 1] ?? 0;
      const row = scores[i];
      if (row) {
        row[j] = left[i] === right[j] ? next : Math.max(down, across);
      }
    }
  }
  return scores;
}
